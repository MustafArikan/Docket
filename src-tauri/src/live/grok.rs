use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use chrono::DateTime;
use serde::Deserialize;
use serde_json::Value;

use super::Session;

const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_SESSIONS: usize = 64;

#[derive(Deserialize)]
struct Active {
    session_id: String,
    pid: u32,
    pid_start: Option<u64>,
    cwd: Option<String>,
    opened_at: Option<String>,
}

pub(super) fn read_sessions() -> Result<Vec<Session>, String> {
    // Grok honours $GROK_HOME (default ~/.grok) for all of its state.
    let home = std::env::var_os("GROK_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| dirs::home_dir().map(|home| home.join(".grok")))
        .ok_or_else(|| "Grok directory not found.".to_owned())?;
    let presence = dirs::config_dir().map(|dir| dir.join("dev.mustafarikan.docket/grok-presence"));
    read_from(&home, presence.as_deref(), pid_alive)
}

fn read_from(
    home: &Path,
    presence: Option<&Path>,
    alive: impl Fn(u32, Option<u64>) -> bool,
) -> Result<Vec<Session>, String> {
    if !home.is_dir() {
        return Err("Grok is not installed.".into());
    }
    // Grok removes a session from this list when it closes; no file means no open session.
    let Some(bytes) = read_small(&home.join("active_sessions.json")) else {
        return Ok(Vec::new());
    };
    let active: Vec<Active> =
        serde_json::from_slice(&bytes).map_err(|_| "Could not read the Grok session list.".to_owned())?;
    Ok(active
        .into_iter()
        .filter(|row| valid_id(&row.session_id) && alive(row.pid, row.pid_start))
        .take(MAX_SESSIONS)
        .filter_map(|row| session(home, presence, row))
        .collect())
}

fn session(home: &Path, presence: Option<&Path>, row: Active) -> Option<Session> {
    let dir = home.join("agent-host/sessions").join(&row.session_id);
    let meta: Value = read_small(&dir.join("meta.json"))
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null);
    if meta["isArchived"].as_bool() == Some(true) {
        return None;
    }
    let report: Value = presence
        .and_then(|dir| read_small(&dir.join(format!("{}.json", row.session_id))))
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|report: &Value| report["session_id"].as_str() == Some(row.session_id.as_str()))
        .unwrap_or(Value::Null);
    let text = |name: &str| read_small(&dir.join(name)).and_then(|bytes| label(String::from_utf8(bytes).ok()?.trim()));
    let updated_at = text("grok-last-active-at")
        .or(row.opened_at)
        .and_then(|time| DateTime::parse_from_rfc3339(&time).ok())
        .map(|time| time.timestamp())
        .or_else(|| meta["updatedAtMs"].as_i64().map(|ms| ms / 1000))
        .unwrap_or(0);
    Some(Session {
        id: row.session_id,
        provider: "grok",
        title: meta["title"].as_str().and_then(label).unwrap_or_else(|| "Grok session".into()),
        project: row
            .cwd
            .as_deref()
            .and_then(|cwd| Path::new(cwd).file_name()?.to_str())
            .and_then(label),
        model: report["model"].as_str().and_then(label).or_else(|| text("grok-session-model")),
        updated_at,
        can_compact: false,
        context_percent: report["context_percent"]
            .as_f64()
            .filter(|percent| (0.0..=100.0).contains(percent)),
        // The status line runs at each turn start and end; `working` is whether a turn was in flight.
        message: match report["working"].as_bool() {
            Some(true) => Some("Working"),
            Some(false) => Some("Idle"),
            None => None,
        },
        pid: Some(row.pid),
        terminal_compact: false,
    })
}

fn read_small(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path).ok()?.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_FILE_BYTES).then_some(bytes)
}

fn label(value: &str) -> Option<String> {
    let value: String = value.chars().filter(|c| !c.is_control()).take(160).collect();
    (!value.trim().is_empty()).then_some(value)
}

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

/// A recycled pid is not the same process: Grok records the start time from /proc/<pid>/stat.
#[cfg(target_os = "linux")]
pub(super) fn pid_alive(pid: u32, pid_start: Option<u64>) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    // Field 22 (starttime); the command name before ')' may contain spaces.
    let start = stat
        .rsplit_once(')')
        .and_then(|(_, rest)| rest.split_whitespace().nth(19)?.parse::<u64>().ok());
    pid_start.is_none() || start == pid_start
}

// shortcut: no liveness check outside Linux, trusts Grok's own list; add a platform process probe if stale rows show up.
#[cfg(not(target_os = "linux"))]
pub(super) fn pid_alive(_pid: u32, _pid_start: Option<u64>) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("docket-grok-{}-{nanos}-{counter}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, contents: &str) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const ACTIVE: &str = r#"[
        {"session_id":"live","pid":10,"pid_start":5,"cwd":"/work/docket","opened_at":"2026-12-04T12:58:55.677248539Z"},
        {"session_id":"dead","pid":11,"pid_start":5,"cwd":"/work/x","opened_at":"2026-12-04T12:58:55Z"},
        {"session_id":"archived","pid":10,"pid_start":5,"cwd":"/work/y","opened_at":"2026-12-04T12:58:55Z"},
        {"session_id":"../escape","pid":10,"pid_start":5,"cwd":"/","opened_at":"2026-12-04T12:58:55Z"}
    ]"#;

    #[test]
    fn reads_live_sessions_and_drops_dead_archived_and_unsafe_rows() {
        let home = Fixture::new();
        let presence = Fixture::new();
        home.write("active_sessions.json", ACTIVE);
        home.write("agent-host/sessions/live/meta.json", r#"{"title":"Plan","isArchived":false}"#);
        home.write("agent-host/sessions/live/grok-session-model", "grok-4.7\n");
        home.write("agent-host/sessions/live/grok-last-active-at", "2026-12-04T13:10:35.599812136+00:00");
        home.write("agent-host/sessions/archived/meta.json", r#"{"title":"Old","isArchived":true}"#);
        presence.write("live.json", r#"{"session_id":"live","context_percent":12,"working":true}"#);

        let sessions = read_from(&home.0, Some(&presence.0), |pid, start| pid == 10 && start == Some(5)).unwrap();
        assert_eq!(sessions.len(), 1);
        let session = &sessions[0];
        assert_eq!((session.id.as_str(), session.provider, session.title.as_str()), ("live", "grok", "Plan"));
        assert_eq!(session.project.as_deref(), Some("docket"));
        assert_eq!(session.model.as_deref(), Some("grok-4.7"));
        assert_eq!(session.updated_at, 1796389835);
        assert_eq!(session.context_percent, Some(12.0));
        assert_eq!(session.message, Some("Working"));
        assert!(!session.can_compact);
    }

    #[test]
    fn missing_files_are_no_sessions_or_defaults_never_invented_values() {
        let home = Fixture::new();
        assert!(read_from(&home.0.join("absent"), None, |_, _| true).is_err());
        assert!(read_from(&home.0, None, |_, _| true).unwrap().is_empty());
        home.write("active_sessions.json", r#"[{"session_id":"bare","pid":1,"pid_start":null,"cwd":null,"opened_at":null}]"#);
        let sessions = read_from(&home.0, None, |_, _| true).unwrap();
        assert_eq!(sessions[0].title, "Grok session");
        assert!(sessions[0].model.is_none() && sessions[0].context_percent.is_none() && sessions[0].message.is_none());
        home.write("active_sessions.json", "{broken");
        assert!(read_from(&home.0, None, |_, _| true).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pid_check_rejects_dead_and_recycled_pids() {
        let own = std::process::id();
        assert!(pid_alive(own, None));
        assert!(!pid_alive(own, Some(u64::MAX)));
        assert!(!pid_alive(u32::MAX, None));
    }
}
