use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use tokio::{io::AsyncReadExt, process::Command};

const MAX_ENTRIES: usize = 50_000;
const MAX_SCAN_BYTES: u64 = 128 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 2 * 1024 * 1024;

pub struct Session {
    pub id: String,
    pub title: String,
    pub project: Option<String>,
    pub model: Option<String>,
    pub session_id: String,
    pub updated_at: i64,
    pub message: &'static str,
    pub context_percent: Option<f64>,
    pub pid: u32,
}

pub async fn read_sessions() -> Result<Vec<Session>, String> {
    let executable = dirs::home_dir()
        .map(|home| {
            home.join(if cfg!(windows) {
                ".local/bin/claude.exe"
            } else {
                ".local/bin/claude"
            })
        })
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("claude"));
    let unavailable = || "Could not read the list of open Claude Code sessions.".to_owned();
    let mut child = Command::new(executable)
        .args(["agents", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| unavailable())?;
    let mut stdout = child.stdout.take().ok_or_else(unavailable)?;
    let output = tokio::time::timeout(Duration::from_secs(3), async {
        let mut data = Vec::new();
        (&mut stdout)
            .take(1_048_577)
            .read_to_end(&mut data)
            .await
            .ok()?;
        if data.len() > 1_048_576 || !child.wait().await.ok()?.success() {
            return None;
        }
        Some(data)
    })
    .await
    .ok()
    .flatten()
    .ok_or_else(unavailable)?;
    let mut sessions = claude_sessions(&output).ok_or_else(unavailable)?;
    read_session_models(&mut sessions);
    if let Some(directory) = dirs::config_dir() {
        read_session_context(&mut sessions, &directory.join("dev.mustafarikan.docket/claude-presence"));
    }
    Ok(sessions)
}

fn claude_sessions(output: &[u8]) -> Option<Vec<Session>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Row {
        session_id: Option<String>,
        pid: Option<u32>,
        cwd: String,
        name: Option<String>,
        status: Option<String>,
        started_at: i64,
        model: Option<String>,
    }

    let rows: Vec<Row> = serde_json::from_slice(output).ok()?;
    Some(
        rows.into_iter()
            .filter_map(|row| {
                let message = match row.status.as_deref()? {
                    "idle" => "Idle",
                    "waiting" => "Bekliyor",
                    "busy" => "Working",
                    _ => return None,
                };
                let pid = row.pid.filter(|&pid| pid != 0)?;
                let session_id = row.session_id.filter(|id| !id.is_empty())?;
                let project = Path::new(&row.cwd)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_owned);
                Some(Session {
                    id: format!("{pid}:{session_id}"),
                    session_id,
                    title: row
                        .name
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or_else(|| "Claude Code session".into()),
                    project,
                    model: row.model.filter(|model| valid_model(model)),
                    updated_at: row.started_at / 1000,
                    message,
                    context_percent: None,
                    pid,
                })
            })
            .collect(),
    )
}

/// Context use written per session by integrations/claude/statusline.mjs.
fn read_session_context(sessions: &mut [Session], directory: &Path) {
    for session in sessions {
        let id = &session.session_id;
        if !(1..=128).contains(&id.len())
            || !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            continue;
        }
        let mut data = Vec::new();
        let read = File::open(directory.join(format!("{id}.json")))
            .and_then(|file| file.take(4097).read_to_end(&mut data));
        if read.is_err() || data.len() > 4096 {
            continue;
        }
        session.context_percent = serde_json::from_slice::<Value>(&data)
            .ok()
            .filter(|report| report["session_id"].as_str() == Some(id.as_str()))
            .and_then(|report| report["context_percent"].as_f64())
            .filter(|percent| (0.0..=100.0).contains(percent));
    }
}

pub(crate) fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model != "<synthetic>"
        && model
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-/".contains(&byte))
}

pub(crate) fn projects_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        let path = PathBuf::from(path);
        return path.is_absolute().then(|| path.join("projects"));
    }
    dirs::home_dir().map(|home| home.join(".claude/projects"))
}

fn read_session_models(sessions: &mut [Session]) {
    let Some(root) = projects_dir() else {
        return;
    };
    let active: HashMap<_, _> = sessions
        .iter()
        .map(|session| (session.session_id.as_str(), session.updated_at))
        .collect();
    if active.is_empty() {
        return;
    }
    let start = active.values().copied().min().unwrap_or_default();
    let mut directories = vec![root];
    let mut files = Vec::new();
    let mut entries = 0;
    'walk: while let Some(directory) = directories.pop() {
        let Ok(items) = directory.read_dir() else {
            continue;
        };
        for item in items {
            entries += 1;
            if entries > MAX_ENTRIES {
                break 'walk;
            }
            let Ok(item) = item else { continue };
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_dir() {
                directories.push(item.path());
            } else if kind.is_file()
                && item.path().extension().is_some_and(|extension| extension == "jsonl")
            {
                let Ok(meta) = item.metadata() else { continue };
                let Ok(modified) = meta.modified() else { continue };
                let modified = DateTime::<Utc>::from(modified).timestamp();
                if modified >= start {
                    files.push((item.path(), modified));
                }
            }
        }
    }
    files.sort_unstable_by_key(|(_, modified)| std::cmp::Reverse(*modified));

    let mut models = HashMap::<String, (i64, String)>::new();
    let mut remaining = MAX_SCAN_BYTES;
    for (path, _) in files {
        if remaining == 0 {
            break;
        }
        let Ok(file) = File::open(path) else { continue };
        let Ok(length) = file.metadata().map(|meta| meta.len()) else {
            continue;
        };
        let limit = remaining.min(MAX_FILE_BYTES);
        let offset = length.saturating_sub(limit);
        let mut reader = BufReader::new(file);
        if offset > 0 {
            if reader.seek(SeekFrom::Start(offset - 1)).is_err() {
                continue;
            }
            let mut previous = [0];
            if reader.read_exact(&mut previous).is_err()
                || reader.seek(SeekFrom::Start(offset)).is_err()
            {
                continue;
            }
            if previous[0] != b'\n' {
                let mut discarded = Vec::new();
                if reader.read_until(b'\n', &mut discarded).is_err() {
                    continue;
                }
            }
        }
        let mut reader = reader.take(length - offset);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) if line.ends_with(b"\n") && line.len() <= MAX_LINE_BYTES => {
                    let Ok(record) = serde_json::from_slice::<Value>(&line) else {
                        continue;
                    };
                    let (Some(session), Some(timestamp), Some(model)) = (
                        record["sessionId"].as_str(),
                        record["timestamp"]
                            .as_str()
                            .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
                            .map(|time| time.timestamp()),
                        record.pointer("/message/model").and_then(Value::as_str),
                    ) else {
                        continue;
                    };
                    if record["type"].as_str() != Some("assistant")
                        || !active.contains_key(session)
                        || timestamp < active[session]
                        || !valid_model(model)
                    {
                        continue;
                    }
                    if models
                        .get(session)
                        .map_or(true, |(old, _)| timestamp > *old)
                    {
                        models.insert(session.to_owned(), (timestamp, model.to_owned()));
                    }
                }
                Ok(_) | Err(_) => break,
            }
        }
        remaining = remaining.saturating_sub(length - offset);
    }
    for session in sessions {
        if let Some((_, model)) = models.remove(&session.session_id) {
            session.model.get_or_insert(model);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_idle_and_busy_processes_visible() {
        let rows = claude_sessions(
            br#"[
                {"sessionId":"idle-id","pid":123,"cwd":"/work/docket","name":"","status":"idle","startedAt":2000},
                {"sessionId":"busy-id","pid":124,"cwd":"/work/other","status":"busy","startedAt":3000}
            ]"#,
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].id, "124:busy-id");
        assert_eq!(rows[1].message, "Working");
        assert_eq!(rows[0].id, "123:idle-id");
        assert_eq!(rows[0].title, "Claude Code session");
        assert_eq!(rows[0].project.as_deref(), Some("docket"));
        assert_eq!(rows[0].message, "Idle");
        assert!(!valid_model("<synthetic>"));
        assert!(!valid_model("not a model"));
    }

    #[test]
    fn context_comes_only_from_the_matching_session_report() {
        let directory = std::env::temp_dir().join(format!("docket-claude-ctx-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("a.json"), r#"{"session_id":"a","context_percent":61.5}"#).unwrap();
        std::fs::write(directory.join("b.json"), r#"{"session_id":"other","context_percent":10}"#).unwrap();
        std::fs::write(directory.join("c.json"), r#"{"session_id":"c","context_percent":140}"#).unwrap();
        let mut sessions = claude_sessions(
            br#"[
                {"sessionId":"a","pid":1,"cwd":"/w","status":"idle","startedAt":1},
                {"sessionId":"b","pid":2,"cwd":"/w","status":"idle","startedAt":1},
                {"sessionId":"c","pid":3,"cwd":"/w","status":"idle","startedAt":1},
                {"sessionId":"none","pid":4,"cwd":"/w","status":"idle","startedAt":1}
            ]"#,
        )
        .unwrap();
        read_session_context(&mut sessions, &directory);
        std::fs::remove_dir_all(&directory).unwrap();
        let context: Vec<_> = sessions.iter().map(|session| session.context_percent).collect();
        assert_eq!(context, vec![Some(61.5), None, None, None]);
    }
}
