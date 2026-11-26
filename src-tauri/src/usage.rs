use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt},
    process::Command,
};

const HOUR: i64 = 3600;
const BUCKET_COUNT: usize = 24;
const MAX_ENTRIES: usize = 50_000;
const MAX_SCAN_BYTES: u64 = 128 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RPC_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Available,
    Partial,
    Unavailable,
}

#[derive(Serialize)]
struct Source<T> {
    status: Status,
    data: Option<T>,
}

impl<T> Source<T> {
    fn unavailable() -> Self {
        Self {
            status: Status::Unavailable,
            data: None,
        }
    }
}

#[derive(Serialize)]
pub struct CodexUsage {
    quota: Source<Quota>,
    usage: Source<Vec<HourPoint>>,
}

#[derive(Serialize)]
struct Quota {
    primary: Option<QuotaWindow>,
    secondary: Option<QuotaWindow>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuotaWindow {
    used_percent: f64,
    window_duration_mins: Option<u32>,
    resets_at: Option<i64>,
}

#[derive(Serialize)]
struct HourPoint {
    timestamp: i64,
    tokens: Option<u64>,
    models: BTreeMap<String, u64>,
}

#[tauri::command]
pub async fn get_codex_usage() -> CodexUsage {
    let history = tauri::async_runtime::spawn_blocking(read_history);
    CodexUsage {
        quota: read_rpc(json!({"id": 2, "method": "account/rateLimits/read"}))
            .await
            .as_ref()
            .map(quota_response)
            .unwrap_or_else(Source::unavailable),
        usage: history.await.unwrap_or_else(|_| Source::unavailable()),
    }
}

fn codex_data_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CODEX_HOME") {
        return Some(PathBuf::from(path)).filter(|path| path.is_absolute());
    }
    dirs::home_dir().map(|home| home.join(".codex"))
}

fn codex_executable() -> Option<PathBuf> {
    let mut dirs = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        dirs.extend([home.join(".local/bin"), home.join(".cargo/bin")]);
    }
    #[cfg(target_os = "macos")]
    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    #[cfg(windows)]
    if let Some(app_data) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(app_data).join("npm"));
    }
    dirs.into_iter()
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| codex_in(&dir))
}

#[cfg(not(windows))]
fn codex_in(dir: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    let executable = fs::canonicalize(dir.join("codex")).ok()?;
    let executable = if executable.file_name()?.to_str()? == "codex.js" {
        npm_native_binary(executable.parent()?.parent()?.parent()?)?
    } else {
        executable
    };
    let metadata = executable.metadata().ok()?;
    (metadata.is_file() && metadata.permissions().mode() & 0o111 != 0).then_some(executable)
}

#[cfg(windows)]
fn codex_in(dir: &Path) -> Option<PathBuf> {
    let executable = dir.join("codex.exe");
    if executable.is_file() {
        return Some(executable);
    }
    npm_native_binary(&dir.join("node_modules").join("@openai"))
}

fn npm_native_binary(scope: &Path) -> Option<PathBuf> {
    let (platform, suffix, extension) = match std::env::consts::OS {
        "windows" => ("win32", "pc-windows-msvc", "codex.exe"),
        "macos" => ("darwin", "apple-darwin", "codex"),
        "linux" => ("linux", "unknown-linux-musl", "codex"),
        _ => return None,
    };
    let (architecture, triple_arch) = match std::env::consts::ARCH {
        "x86_64" => ("x64", "x86_64"),
        "aarch64" => ("arm64", "aarch64"),
        _ => return None,
    };
    let package = format!("codex-{platform}-{architecture}");
    let launcher_package = scope.join("codex");
    [
        scope.join(&package).join("vendor"),
        launcher_package
            .join("node_modules/@openai")
            .join(package)
            .join("vendor"),
        launcher_package.join("vendor"),
    ]
    .into_iter()
    .flat_map(|vendor| {
        let target = vendor.join(format!("{triple_arch}-{suffix}"));
        ["bin", "codex"].map(|bin| target.join(bin).join(extension))
    })
    .find(|executable| executable.is_file())
}

async fn read_rpc(request: Value) -> Option<Value> {
    tokio::time::timeout(Duration::from_secs(10), app_server_request(request))
        .await
        .ok()
        .flatten()
}

async fn app_server_request(request: Value) -> Option<Value> {
    let executable = codex_executable()?;
    let mut command = Command::new(executable);
    command
        .args(["app-server", "--listen", "stdio://"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let mut child = command.spawn().ok()?;
    let mut input = child.stdin.take()?;
    let mut output = tokio::io::BufReader::new(child.stdout.take()?.take(MAX_RPC_BYTES));
    send_request(
        &mut input,
        json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"docket","version":env!("CARGO_PKG_VERSION")}}}),
    )
    .await?;
    read_response(&mut output, 1).await?;
    send_request(&mut input, json!({"method":"initialized"})).await?;
    send_request(&mut input, request).await?;
    let result = read_response(&mut output, 2).await;
    let _ = child.kill().await;
    result
}

async fn send_request(input: &mut tokio::process::ChildStdin, request: Value) -> Option<()> {
    let mut serialized = serde_json::to_vec(&request).ok()?;
    serialized.push(b'\n');
    input.write_all(&serialized).await.ok()
}

async fn read_response(
    output: &mut (impl tokio::io::AsyncBufRead + Unpin),
    id: u64,
) -> Option<Value> {
    let mut line = Vec::new();
    while output.read_until(b'\n', &mut line).await.ok()? != 0 {
        if let Ok(mut value) = serde_json::from_slice::<Value>(&line) {
            if value["id"].as_u64() == Some(id) {
                return value.as_object_mut()?.remove("result");
            }
        }
        line.clear();
    }
    None
}

fn quota_response(result: &Value) -> Source<Quota> {
    let snapshot = result
        .pointer("/rateLimitsByLimitId/codex")
        .filter(|snapshot| snapshot.is_object())
        .unwrap_or(&result["rateLimits"]);
    let window = |key: &str| {
        let mut window = serde_json::from_value::<QuotaWindow>(snapshot[key].clone()).ok()?;
        window.window_duration_mins = window.window_duration_mins.filter(|duration| *duration > 0);
        window.resets_at = window
            .resets_at
            .filter(|time| *time > 0 && DateTime::from_timestamp(*time, 0).is_some());
        (0.0..=100.0)
            .contains(&window.used_percent)
            .then_some(window)
    };
    let quota = Quota {
        primary: window("primary"),
        secondary: window("secondary"),
    };
    let status = match (&quota.primary, &quota.secondary) {
        (Some(_), Some(_)) => Status::Available,
        (None, None) => return Source::unavailable(),
        _ => Status::Partial,
    };
    Source {
        status,
        data: Some(quota),
    }
}

struct History {
    points: Vec<HourPoint>,
    now: i64,
    seen: HashSet<(i64, u32, u64, u64)>,
    incomplete: bool,
}

impl History {
    fn new(now: i64) -> Self {
        let current = now.div_euclid(HOUR) * HOUR;
        let points = (0..BUCKET_COUNT)
            .rev()
            .map(|offset| HourPoint {
                timestamp: current - offset as i64 * HOUR,
                tokens: None,
                models: BTreeMap::new(),
            })
            .collect();
        Self {
            points,
            now,
            seen: HashSet::new(),
            incomplete: false,
        }
    }

    #[cfg(test)]
    fn add(&mut self, time: i64, total: u64, last: u64, previous: &mut Option<u64>) {
        self.add_observation(time, 0, total, last, previous, "");
    }

    fn add_observation(
        &mut self,
        time: i64,
        nanos: u32,
        total: u64,
        last: u64,
        previous: &mut Option<u64>,
        model: &str,
    ) {
        let start = self.points[0].timestamp;
        let delta = match previous.replace(total) {
            Some(old) => total.checked_sub(old),
            None if total == last => Some(total),
            None => None,
        };
        if time < start || time > self.now || delta == Some(0) {
            return;
        }
        if delta != Some(last) {
            self.incomplete = true;
            return;
        }
        if !self.seen.insert((time, nanos, total, last)) {
            return;
        }
        let bucket = &mut self.points[((time - start) / HOUR) as usize];
        match bucket.tokens.unwrap_or_default().checked_add(last) {
            Some(tokens) => {
                bucket.tokens = Some(tokens);
                if let Some(tokens) = bucket.models.get_mut(model) {
                    *tokens += last;
                } else {
                    bucket.models.insert(model.to_owned(), last);
                }
            }
            None => self.incomplete = true,
        }
    }

    fn source(self) -> Source<Vec<HourPoint>> {
        let has_usage = self.points.iter().any(|point| point.tokens.is_some());
        let status = if self.incomplete {
            Status::Partial
        } else if has_usage {
            Status::Available
        } else {
            Status::Unavailable
        };
        Source {
            status,
            data: has_usage.then_some(self.points),
        }
    }
}

#[derive(Deserialize)]
struct RolloutRecord<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    timestamp: &'a str,
    #[serde(borrow)]
    payload: RolloutPayload<'a>,
}

#[derive(Deserialize)]
struct RolloutPayload<'a> {
    #[serde(rename = "type", default)]
    kind: &'a str,
    info: Option<TokenCount>,
    model: Option<String>,
}

#[derive(Deserialize)]
struct TokenCount {
    total_token_usage: TokenTotal,
    last_token_usage: TokenTotal,
}

#[derive(Deserialize)]
struct TokenTotal {
    total_tokens: u64,
}

fn session_files(root: &Path, start: i64, incomplete: &mut bool) -> Vec<(PathBuf, i64)> {
    let mut directories = vec![root.join("sessions"), root.join("archived_sessions")];
    let mut files = Vec::new();
    let mut entries = 0;
    while let Some(path) = directories.pop() {
        if fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_symlink()) {
            *incomplete = true;
            continue;
        }
        let directory = match path.read_dir() {
            Ok(directory) => directory,
            Err(error) => {
                *incomplete |= error.kind() != std::io::ErrorKind::NotFound;
                continue;
            }
        };
        for entry in directory {
            entries += 1;
            if entries > MAX_ENTRIES {
                *incomplete = true;
                return files;
            }
            let Ok(entry) = entry else {
                *incomplete = true;
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                *incomplete = true;
                continue;
            };
            if kind.is_dir() {
                directories.push(entry.path());
                continue;
            }
            if !kind.is_file()
                || !entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(".jsonl"))
            {
                continue;
            }
            let modified = entry.metadata().and_then(|metadata| metadata.modified());
            let modified = modified.map(|time| DateTime::<Utc>::from(time).timestamp());
            if modified.as_ref().is_ok_and(|time| *time < start) {
                continue;
            }
            *incomplete |= modified.is_err();
            files.push((entry.path(), modified.unwrap_or(0)));
        }
    }
    files
}

fn read_history() -> Source<Vec<HourPoint>> {
    let Some(root) = codex_data_dir() else {
        return Source::unavailable();
    };
    let mut history = History::new(Utc::now().timestamp());
    let mut files = session_files(&root, history.points[0].timestamp, &mut history.incomplete);
    files.sort_unstable_by_key(|(_, modified)| std::cmp::Reverse(*modified));

    let mut remaining = MAX_SCAN_BYTES;
    let mut seen_files = HashSet::new();
    for (path, _) in files {
        if !seen_files.insert(path.file_name().map(|name| name.to_os_string())) {
            continue;
        }
        if remaining == 0 {
            history.incomplete = true;
            break;
        }
        let Ok(mut file) = File::open(path) else {
            history.incomplete = true;
            continue;
        };
        let limit = remaining.min(MAX_FILE_BYTES);
        let Ok(length) = file.metadata().map(|metadata| metadata.len()) else {
            history.incomplete = true;
            continue;
        };
        match read_rollout_tail(&mut file, length, limit, &mut history) {
            Ok(read) => remaining -= read,
            Err(_) => history.incomplete = true,
        }
    }
    history.source()
}

fn read_rollout_tail(
    mut file: impl Read + Seek,
    length: u64,
    limit: u64,
    history: &mut History,
) -> std::io::Result<u64> {
    let offset = length.saturating_sub(limit);
    let mut truncated_prefix = false;
    if offset > 0 {
        history.incomplete = true;
        file.seek(SeekFrom::Start(offset - 1))?;
        let mut previous = [0];
        file.read_exact(&mut previous)?;
        truncated_prefix = previous[0] != b'\n';
    }
    Ok(read_rollout(
        BufReader::new(file.take(limit)),
        limit,
        truncated_prefix,
        offset > 0,
        history,
    ))
}

fn read_rollout(
    mut reader: impl BufRead,
    limit: u64,
    mut truncated_prefix: bool,
    mut skip_baseline: bool,
    history: &mut History,
) -> u64 {
    let mut previous = None;
    let mut model = String::new();
    let mut line = Vec::new();
    let mut read = 0;
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(count) => read += count as u64,
            Err(_) => {
                history.incomplete = true;
                break;
            }
        }
        if std::mem::take(&mut truncated_prefix) {
            continue;
        }
        if !line.ends_with(b"\n") {
            // Codex may be appending the last record when Docket reads it.
            history.incomplete = true;
            break;
        }
        if ![
            b"\"token_count\"".as_slice(),
            b"\"turn_context\"",
            b"\"task_started\"",
        ]
        .iter()
        .any(|kind| line.windows(kind.len()).any(|part| part == *kind))
        {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<RolloutRecord<'_>>(&line) else {
            history.incomplete = true;
            continue;
        };
        match (record.kind, record.payload.kind) {
            ("turn_context", _) => {
                model = record.payload.model.unwrap_or_default();
                continue;
            }
            ("event_msg", "task_started") => {
                model.clear();
                continue;
            }
            ("event_msg", "token_count") => {}
            _ => continue,
        }
        let Some(info) = record.payload.info else {
            continue;
        };
        if std::mem::take(&mut skip_baseline) {
            previous = Some(info.total_token_usage.total_tokens);
            continue;
        }
        let Ok(time) = DateTime::parse_from_rfc3339(record.timestamp) else {
            history.incomplete = true;
            continue;
        };
        history.add_observation(
            time.timestamp(),
            time.timestamp_subsec_nanos(),
            info.total_token_usage.total_tokens,
            info.last_token_usage.total_tokens,
            &mut previous,
            &model,
        );
    }
    history.incomplete |= read == limit;
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_uses_codex_bucket_and_preserves_missing_window_fields() {
        let quota = quota_response(&serde_json::json!({
            "rateLimits": {"primary": {"usedPercent": 1}},
            "rateLimitsByLimitId": {"codex": {
                "primary": {"usedPercent": 100, "windowDurationMins": 300},
                "secondary": {"usedPercent": 101}
            }}
        }));
        assert_eq!(quota.status, Status::Partial);
        let quota = quota.data.unwrap();
        let primary = quota.primary.unwrap();
        assert_eq!(primary.used_percent, 100.0);
        assert_eq!(primary.window_duration_mins, Some(300));
        assert_eq!(primary.resets_at, None);
        assert!(quota.secondary.is_none());
    }

    #[test]
    fn history_uses_counter_deltas_and_preserves_unknown_hours() {
        let mut history = History::new(14_400);
        let mut previous = None;
        for (time, total, last) in [(3600, 9, 9), (3600, 9, 9), (3601, 12, 3), (10800, 17, 5)] {
            history.add(time, total, last, &mut previous);
        }
        // A fork may copy the parent event with its original timestamp and counters.
        history.add(3600, 9, 9, &mut None);
        assert_eq!(history.points[20].tokens, Some(12));
        assert_eq!(history.points[21].tokens, None);
        assert_eq!(history.points[22].tokens, Some(5));
        assert_eq!(history.points[23].tokens, None);
    }

    #[test]
    fn history_does_not_attribute_missing_baseline_or_counter_reset() {
        let mut history = History::new(14_400);
        let mut previous = None;
        history.add(14_000, 1000, 10, &mut previous);
        history.add(14_001, 15, 15, &mut previous);
        assert_eq!(history.points[22].tokens, None);
        assert!(history.incomplete);
    }

    #[test]
    fn reads_usage_records_across_midnight_and_ignores_unfinished_line() {
        let mut history = History::new(87_600);
        let row = |timestamp, total, last| {
            serde_json::json!({
                "type": "event_msg",
                "timestamp": timestamp,
                "payload": {"type":"token_count", "info": {
                    "total_token_usage":{"total_tokens":total},
                    "last_token_usage":{"total_tokens":last}
                }}
            })
        };
        let log = format!(
            "{}\n{}\n{{\"incomplete\":",
            row("1970-01-01T23:59:59.123Z", 12, 12),
            row("1970-01-02T00:00:00.123Z", 20, 8)
        );
        assert_eq!(
            read_rollout(log.as_bytes(), 4096, false, false, &mut history),
            log.len() as u64
        );
        assert_eq!(history.points[22].tokens, Some(12));
        assert_eq!(history.points[23].tokens, Some(8));
        assert!(history.incomplete);
    }

    #[test]
    fn apportions_usage_by_turn_model_without_losing_unknown_tokens() {
        let mut history = History::new(3610);
        let event = |second, kind, payload| {
            json!({
                "timestamp": format!("1970-01-01T01:00:0{second}Z"),
                "type": kind, "payload": payload,
            })
        };
        let tokens = |second, total, last| {
            event(
                second,
                "event_msg",
                json!({
                    "type":"token_count", "info":{
                        "total_token_usage":{"total_tokens":total},
                        "last_token_usage":{"total_tokens":last}
                    }
                }),
            )
        };
        let records = [
            tokens(0, 2, 2),
            event(1, "turn_context", json!({"model":"gpt-a"})),
            tokens(2, 5, 3),
            tokens(3, 5, 3),
            event(4, "turn_context", json!({"model":"gpt-b"})),
            tokens(5, 10, 5),
            event(6, "event_msg", json!({"type":"task_started"})),
            tokens(7, 17, 7),
        ];
        let log: String = records.iter().map(|record| format!("{record}\n")).collect();
        read_rollout(log.as_bytes(), 4096, false, false, &mut history);
        let point = &history.points[23];
        assert_eq!(point.tokens, Some(17));
        assert_eq!(
            point.models,
            BTreeMap::from([("".into(), 9), ("gpt-a".into(), 3), ("gpt-b".into(), 5),])
        );
        assert!(!history.incomplete);
    }

    #[test]
    fn bounded_tail_keeps_recent_observations_without_counting_its_baseline() {
        let mut history = History::new(3600);
        let row = |total, last| {
            format!(
                "{{\"type\":\"event_msg\",\"timestamp\":\"1970-01-01T01:00:00Z\",\"payload\":{{\"type\":\"token_count\",\"info\":{{\"total_token_usage\":{{\"total_tokens\":{total}}},\"last_token_usage\":{{\"total_tokens\":{last}}}}}}}}}\n"
            )
        };
        let data = format!("truncated-prefix\n{}{}", row(10, 10), row(14, 4));
        let len = data.len() as u64;
        assert_eq!(
            read_rollout_tail(std::io::Cursor::new(data), len, len - 5, &mut history).unwrap(),
            len - 5
        );
        assert_eq!(history.points[23].tokens, Some(4));
        assert!(history.incomplete);
    }
}
