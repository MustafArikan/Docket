use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;

use super::Session;

const PRESENCE_TTL_MS: u128 = 15 * 60 * 1000;
const MAX_REPORT_BYTES: u64 = 4096;
const MAX_REPORTS: usize = 256;

#[derive(Deserialize)]
struct Presence {
    session_id: String,
    title: Option<String>,
    project: Option<String>,
    model: Option<String>,
    state: String,
    context_percent: Option<f64>,
    #[serde(default)]
    pending_confirmation: bool,
    observed_at: u128,
    /// The agy process that ran the status line, with its /proc start time.
    pid: Option<u32>,
    pid_start: Option<u64>,
}

pub(super) fn read_sessions() -> Result<Vec<Session>, String> {
    let directory = presence_directory()?;
    if !directory.is_dir() {
        return Err("Antigravity henüz oturum bildirmedi. statusLine bağlantısını kontrol et.".into());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Sistem saati okunamadı.".to_owned())?
        .as_millis();
    read_reports(&directory, now)
}

fn presence_directory() -> Result<PathBuf, String> {
    dirs::config_dir()
        .map(|directory| directory.join("dev.mustafarikan.docket/antigravity-presence"))
        .ok_or_else(|| "Docket durum klasörü bulunamadı.".to_owned())
}

fn read_reports(directory: &Path, now: u128) -> Result<Vec<Session>, String> {
    let entries = fs::read_dir(directory).map_err(|_| "Antigravity oturum verileri okunamadı.".to_owned())?;
    let mut paths = BinaryHeap::new();
    for entry in entries.flatten() {
        let Some((path, modified)) = (|| {
            let file_type = entry.file_type().ok()?;
            let path = entry.path();
            if !file_type.is_file() || path.extension().map_or(true, |extension| extension != "json") {
                return None;
            }
            Some((path, entry.metadata().ok()?.modified().ok()?))
        })() else {
            continue;
        };
        paths.push(Reverse((modified, path)));
        if paths.len() > MAX_REPORTS {
            paths.pop();
        }
    }

    Ok(paths
        .into_iter()
        .filter_map(|Reverse((_, path))| read_report(&path, now))
        .collect())
}

fn read_report(path: &Path, now: u128) -> Option<Session> {
    let name = path.file_stem()?.to_str()?;
    if !valid_id(name) || path.metadata().ok()?.len() > MAX_REPORT_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_REPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_REPORT_BYTES {
        return None;
    }
    let report: Presence = serde_json::from_slice(&bytes).ok()?;
    if report.session_id != name
        || !valid_id(&report.session_id)
        || now.checked_sub(report.observed_at)? >= PRESENCE_TTL_MS
    {
        return None;
    }
    let title = clean(report.title, 160).unwrap_or_else(|| "Antigravity oturumu".into());
    let context_percent = report
        .context_percent
        .filter(|percent| percent.is_finite() && (0.0..=100.0).contains(percent));
    let message = if report.pending_confirmation {
        Some("Onay isteği · yalnızca görüntüleme")
    } else {
        match report.state.as_str() {
            "idle" => Some("Boşta"),
            "working" | "tool_use" => Some("Çalışıyor"),
            "reviewing" => Some("İnceliyor"),
            "authenticating" => Some("Oturum açılıyor"),
            "initializing" => Some("Başlatılıyor"),
            "error" => Some("Hata"),
            _ => None,
        }
    };
    Some(Session {
        id: format!("antigravity:{}", report.session_id),
        provider: "antigravity",
        title,
        project: clean(report.project, 128),
        model: clean(report.model, 128),
        updated_at: (report.observed_at / 1000).try_into().ok()?,
        can_compact: false,
        context_percent,
        message,
        pid: report.pid.filter(|&pid| is_agy(pid, report.pid_start)),
        terminal_compact: false,
    })
}

/// A presence file outlives its process: only a live agy with the same start time counts.
fn is_agy(pid: u32, pid_start: Option<u64>) -> bool {
    pid_start.is_some()
        && super::grok::pid_alive(pid, pid_start)
        && fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|comm| comm.trim_end() == "agy")
}

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn clean(value: Option<String>, max_chars: usize) -> Option<String> {
    value.map(|value| {
        value
            .chars()
            .filter(|character| !character.is_control())
            .take(max_chars)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{self, OpenOptions},
        io::Write,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn reads_recent_metadata_and_keeps_confirmation_read_only() {
        let directory = temp_directory();
        let now = 1_700_000_000_000;
        write_report(
            &directory,
            "session-1",
            format!(
                r#"{{"session_id":"session-1","title":"Review","project":"docket","model":"Gemini","state":"reviewing","context_percent":37.5,"pending_confirmation":true,"observed_at":{now}}}"#
            ),
        );

        let sessions = read_reports(&directory, now).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, "antigravity:session-1");
        assert_eq!(sessions[0].message, Some("Onay isteği · yalnızca görüntüleme"));
        assert_eq!(sessions[0].context_percent, Some(37.5));
        assert!(!sessions[0].can_compact);
        assert_eq!(sessions[0].pid, None, "no pid reported");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_stale_mismatched_and_unsafe_reports() {
        let directory = temp_directory();
        let now = 1_700_000_000_000;
        write_report(
            &directory,
            "safe-id",
            format!(r#"{{"session_id":"safe-id","state":"idle","observed_at":{}}}"#, now - PRESENCE_TTL_MS),
        );
        write_report(
            &directory,
            "other-id",
            format!(r#"{{"session_id":"different-id","state":"idle","observed_at":{now}}}"#),
        );
        write_report(
            &directory,
            "unsafe-id",
            format!(r#"{{"session_id":"../escape","state":"idle","observed_at":{now}}}"#),
        );

        assert!(read_reports(&directory, now).unwrap().is_empty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_live_agy_process_is_trusted() {
        let own = std::process::id();
        let stat = fs::read_to_string(format!("/proc/{own}/stat")).unwrap();
        let start = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19).unwrap().parse().ok();
        assert!(!is_agy(own, start), "the test binary is not agy");
        assert!(!is_agy(own, None), "no start time, no trust");
        assert!(!is_agy(u32::MAX, Some(1)));
    }

    fn temp_directory() -> PathBuf {
        // A counter keeps parallel tests apart where the clock is too coarse (Windows, macOS).
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!("docket-ag-{}-{unique}-{counter}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        directory
    }

    fn write_report(directory: &Path, name: &str, content: String) {
        let path = directory.join(format!("{name}.json"));
        let mut file = OpenOptions::new().create_new(true).write(true).open(path).unwrap();
        file.write_all(content.as_bytes()).unwrap();
    }
}
