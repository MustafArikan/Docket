use std::{
    fs,
    io::Read,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;

const MAX_ENTRIES: usize = 256;
const MAX_FILE_BYTES: u64 = 8 * 1024;
const MAX_AGE: u64 = 24 * 60 * 60;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
struct Presence {
    session_id: String,
    updated_at: u64,
    status: String,
    project: Option<String>,
    model: Option<String>,
}

pub(super) fn read_sessions() -> Result<Vec<super::Session>, String> {
    let config = dirs::config_dir().ok_or_else(|| "The Cursor hook is not set up.".to_owned())?;
    read_sessions_from(&config.join("dev.mustafarikan.docket/cursor-presence"), unix_now())
}

fn read_sessions_from(directory: &Path, now: u64) -> Result<Vec<super::Session>, String> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("The Cursor hook is not set up.".into())
        }
        Err(_) => return Err("Could not read Cursor session reports.".into()),
    };

    let mut sessions = Vec::new();
    for (count, entry) in entries.enumerate() {
        if count >= MAX_ENTRIES {
            break;
        }
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json")
            || !entry.file_type().map(|kind| kind.is_file()).unwrap_or(false)
        {
            continue;
        }
        let Ok(file) = fs::File::open(&path) else { continue };
        let mut bytes = Vec::new();
        if file
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.len() as u64 > MAX_FILE_BYTES
        {
            continue;
        }
        let Ok(row) = serde_json::from_slice::<Presence>(&bytes) else { continue };
        if !valid_id(&row.session_id)
            || path.file_stem().and_then(|stem| stem.to_str()) != Some(row.session_id.as_str())
            || !matches!(row.status.as_str(), "idle" | "working")
            || row.updated_at > now.saturating_add(60)
            || now.saturating_sub(row.updated_at) > MAX_AGE
        {
            continue;
        }

        let project = row.project.filter(|value| valid_label(value));
        let model = row.model.filter(|value| valid_label(value));
        sessions.push(super::Session {
            id: row.session_id,
            provider: "cursor",
            title: "Cursor session".into(),
            project,
            model,
            updated_at: row.updated_at as i64,
            can_compact: false,
            context_percent: None,
            message: Some(if row.status == "working" { "Working" } else { "Idle" }),
            pid: None,
            terminal_compact: false,
        });
    }
    Ok(sessions)
}

fn valid_id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn valid_label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 160 && !value.chars().any(char::is_control)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, time::SystemTime};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "docket-cursor-test-{}-{}-{counter}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, contents: &str) {
            fs::write(self.0.join(name), contents).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reports_recent_rows_and_ignores_stale_or_mismatched_rows() {
        let fixture = Fixture::new();
        fixture.write(
            "session-1.json",
            r#"{"session_id":"session-1","updated_at":99000,"status":"idle","project":"repo","model":"model-x"}"#,
        );
        fixture.write(
            "stale.json",
            r#"{"session_id":"stale","updated_at":1,"status":"working"}"#,
        );
        fixture.write(
            "invalid-id.json",
            r#"{"session_id":"../","updated_at":9999,"status":"working"}"#,
        );
        let sessions = read_sessions_from(&fixture.0, 100_000).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, "session-1");
        assert_eq!(sessions[0].message, Some("Idle"));
        assert_eq!(sessions[0].context_percent, None);
        assert!(!sessions[0].can_compact);
    }

    #[test]
    fn excess_entries_do_not_make_the_provider_unavailable() {
        let fixture = Fixture::new();
        for index in 0..(MAX_ENTRIES + 8) {
            fixture.write(
                &format!("session-{index}.json"),
                &format!(
                    r#"{{"session_id":"session-{index}","updated_at":1000,"status":"idle"}}"#
                ),
            );
        }
        assert!(read_sessions_from(&fixture.0, 1000).is_ok());
    }
}
