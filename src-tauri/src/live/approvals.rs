//! Docket side of the hook approval bridge (integrations/approvals.mjs). A hook writes
//! `<id>.json` and waits for `<id>.decision.json`; `docket.alive` tells hooks Docket is running
//! and carries the "Approval scope" setting: `{"at":<unix s>,"scope":"all"|"risky"}`.

use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const MAX_ENTRIES: usize = 256;
const MAX_FILE_BYTES: u64 = 8 * 1024;
const HEARTBEAT: &str = "docket.alive";
/// Providers whose hooks may use the bridge. Codex and OpenCode answer through their own APIs.
const PROVIDERS: [&str; 4] = ["claude", "cursor", "antigravity", "grok"];
/// Their hooks can only deny or defer: Docket's "allow" becomes "Continue" (the agent's own prompt).
const DENY_ONLY: [&str; 1] = ["grok"];
static RISKY_ONLY: AtomicBool = AtomicBool::new(false);

/// "Approval scope": every hooked tool call, or only shell, file write/edit/delete and MCP calls.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    All,
    Risky,
}

/// Published to hooks on the next heartbeat.
pub fn set_scope(scope: Scope) {
    RISKY_ONLY.store(scope == Scope::Risky, Ordering::Relaxed);
}

/// false: Docket's accept only hands the call back to the agent's own prompt ("Continue").
pub(super) fn can_accept(provider: &str) -> bool {
    !DENY_ONLY.contains(&provider)
}

pub(super) struct Request {
    pub id: String,
    pub provider: &'static str,
    pub session_id: String,
    pub cwd: Option<String>,
    pub tool_name: String,
    pub summary: Option<String>,
}

#[derive(Deserialize)]
struct Row {
    id: String,
    provider: String,
    session_id: String,
    cwd: Option<String>,
    tool_name: String,
    summary: Option<String>,
    hook_pid: u32,
}

fn directory() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("dev.mustafarikan.docket/approvals"))
}

/// Keeps `docket.alive` fresh; a hook that finds it stale returns no decision at once.
pub fn start_heartbeat() {
    let Some(dir) = directory() else { return };
    std::thread::spawn(move || loop {
        let scope = if RISKY_ONLY.load(Ordering::Relaxed) { "risky" } else { "all" };
        let _ = beat(&dir, scope);
        std::thread::sleep(Duration::from_secs(3));
    });
}

fn beat(dir: &Path, scope: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    write_private(
        &dir.join(HEARTBEAT),
        format!(r#"{{"at":{now},"scope":"{scope}"}}"#).as_bytes(),
    )
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let _ = fs::remove_file(&temporary);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|_| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn process_alive(pid: u32) -> bool {
    // shortcut: Linux-only liveness check; other platforms trust the hook's own timeout.
    pid != 0 && (!cfg!(target_os = "linux") || Path::new("/proc").join(pid.to_string()).exists())
}

pub(super) fn read_requests() -> Vec<Request> {
    directory().map_or_else(Vec::new, |dir| read_requests_from(&dir))
}

fn read_requests_from(dir: &Path) -> Vec<Request> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .take(MAX_ENTRIES)
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let id = path.file_name()?.to_str()?.strip_suffix(".json")?;
            valid_id(id).then_some(())?;
            read_request(dir, id)
        })
        .collect()
}

fn read_request(dir: &Path, id: &str) -> Option<Request> {
    let path = dir.join(format!("{id}.json"));
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .ok()?
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    let row: Row = serde_json::from_slice(&bytes).ok()?;
    if !process_alive(row.hook_pid) {
        // The hook is gone (killed or crashed); nobody will read a decision.
        let _ = fs::remove_file(&path);
        return None;
    }
    let provider = PROVIDERS.into_iter().find(|p| *p == row.provider)?;
    if row.id != id
        || !(row.session_id.is_empty() || valid_id(&row.session_id))
        || !valid_label(&row.tool_name, 80)
    {
        return None;
    }
    Some(Request {
        id: row.id,
        provider,
        session_id: row.session_id,
        cwd: row.cwd.filter(|cwd| valid_label(cwd, 4096)),
        tool_name: row.tool_name,
        summary: row.summary.filter(|text| valid_label(text, 400)),
    })
}

pub(super) fn answer(provider: &str, id: &str, accept: bool) -> Result<(), String> {
    let dir = directory().ok_or_else(|| "Approvals directory not found.".to_owned())?;
    answer_in(&dir, provider, id, accept)
}

fn answer_in(dir: &Path, provider: &str, id: &str, accept: bool) -> Result<(), String> {
    let pending = valid_id(id)
        .then(|| read_request(dir, id))
        .flatten()
        .is_some_and(|request| request.provider == provider);
    if !pending {
        return Err("This approval request is no longer pending.".into());
    }
    let behavior = if accept { "allow" } else { "deny" };
    write_private(
        &dir.join(format!("{id}.decision.json")),
        format!(r#"{{"behavior":"{behavior}"}}"#).as_bytes(),
    )
    .map_err(|_| "Could not write the decision.".into())
}

fn valid_id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn valid_label(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "docket-approvals-test-{}-{}-{counter}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn request(&self, id: &str, provider: &str, pid: u32) {
            fs::write(
                self.0.join(format!("{id}.json")),
                format!(
                    r#"{{"id":"{id}","provider":"{provider}","session_id":"s-1","cwd":"/w","tool_name":"Bash","summary":"npm test","created_at":1,"hook_pid":{pid}}}"#
                ),
            )
            .unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(target_os = "linux")]
    fn dead_pid() -> u32 {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    }

    #[test]
    fn lists_live_requests_and_drops_dead_or_foreign_ones() {
        let fixture = Fixture::new();
        let me = std::process::id();
        fixture.request("live", "claude", me);
        fixture.request("codex", "codex", me);
        fixture.request("mismatch", "claude", me);
        fs::rename(fixture.0.join("mismatch.json"), fixture.0.join("other.json")).unwrap();
        fs::write(fixture.0.join("live.decision.json"), "{}").unwrap();

        let requests = read_requests_from(&fixture.0);
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].id, "live");
        assert_eq!(requests[0].provider, "claude");
        assert_eq!(requests[0].summary.as_deref(), Some("npm test"));
    }

    // process_alive only checks liveness on Linux (/proc); elsewhere the hook's own timeout cleans up.
    #[cfg(target_os = "linux")]
    #[test]
    fn drops_requests_of_dead_hooks() {
        let fixture = Fixture::new();
        fixture.request("live", "claude", std::process::id());
        fixture.request("dead", "claude", dead_pid());

        let requests = read_requests_from(&fixture.0);
        assert_eq!(requests.len(), 1);
        assert!(!fixture.0.join("dead.json").exists(), "dead hook's request is removed");
    }

    #[test]
    fn writes_a_private_decision_only_for_a_pending_request() {
        let fixture = Fixture::new();
        fixture.request("req-1", "claude", std::process::id());
        assert!(answer_in(&fixture.0, "cursor", "req-1", true).is_err());
        assert!(answer_in(&fixture.0, "claude", "../req-1", true).is_err());
        assert!(answer_in(&fixture.0, "claude", "missing", true).is_err());

        answer_in(&fixture.0, "claude", "req-1", false).unwrap();
        let path = fixture.0.join("req-1.decision.json");
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"behavior":"deny"}"#);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        answer_in(&fixture.0, "claude", "req-1", true).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"behavior":"allow"}"#);

        fixture.request("grok-1", "grok", std::process::id());
        // Deny-only provider: "Continue" still writes allow, which its hook turns into "defer".
        answer_in(&fixture.0, "grok", "grok-1", true).unwrap();
        assert!(!can_accept("grok") && can_accept("cursor"));
        fs::remove_file(fixture.0.join("grok-1.json")).unwrap();
        fs::remove_file(fixture.0.join("grok-1.decision.json")).unwrap();
        let names: Vec<_> = fs::read_dir(&fixture.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "no temp file left: {names:?}");
    }

    #[test]
    fn heartbeat_carries_the_scope_and_settings_default_to_all() {
        let fixture = Fixture::new();
        beat(&fixture.0, "risky").unwrap();
        let alive: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.0.join(HEARTBEAT)).unwrap()).unwrap();
        assert_eq!(alive["scope"], "risky");
        assert!(alive["at"].as_u64().unwrap() > 0);
        assert_eq!(serde_json::to_string(&Scope::Risky).unwrap(), r#""risky""#);
        assert_eq!(serde_json::from_str::<Scope>(r#""all""#).unwrap(), Scope::All);
        assert_eq!(Scope::default(), Scope::All);
    }
}
