use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicI64, Ordering},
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
const MAX_CLAUDE_LINE_BYTES: usize = 2 * 1024 * 1024;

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
    agents: Vec<AgentLimits>,
}

/// One installed coding agent and its last known 5-hour and weekly windows.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentLimits {
    id: &'static str,
    five_hour: Option<LimitWindow>,
    weekly: Option<LimitWindow>,
    /// A single plan-wide window (Grok, free Codex), with the plan's own name for it when given.
    #[serde(skip_serializing_if = "Option::is_none")]
    period: Option<LimitWindow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    period_name: Option<String>,
    /// OpenCode Zen free tier: no published size or window, so only local facts, never a percentage.
    #[serde(skip_serializing_if = "Option::is_none")]
    free: Option<OpenCodeFree>,
    observed_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenCodeFree {
    /// Set only while the latest free-limit error's retry time is still ahead (unix seconds).
    blocked_until: Option<i64>,
    last_hit_at: Option<i64>,
    today_requests: u64,
    today_tokens: u64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct LimitWindow {
    used_percent: f64,
    resets_at: Option<i64>,
    /// The window reset after this value was observed, so it no longer describes the current window.
    stale: bool,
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
    let (quota, _, _) = futures_util::join!(
        read_rpc(json!({"id": 2, "method": "account/rateLimits/read"})),
        refresh_grok_limits(),
        refresh_antigravity_limits(),
    );
    let quota = quota
        .as_ref()
        .map(quota_response)
        .unwrap_or_else(Source::unavailable);
    let (agents, opencode_free) = tauri::async_runtime::spawn_blocking(|| {
        let agents = installed_agents();
        let free = agents.contains(&"opencode").then(cached_opencode_free).flatten();
        (agents, free)
    })
    .await
    .unwrap_or_default();
    let now = Utc::now().timestamp();
    let usage = CodexUsage {
        agents: agents
            .into_iter()
            .map(|id| match id {
                "codex" => codex_limits(quota.data.as_ref(), now),
                "claude" | "antigravity" | "grok" => file_limits(id, now),
                "opencode" => AgentLimits { id, free: opencode_free.clone(), ..Default::default() },
                // Cursor exposes no local 5-hour/weekly source; the UI says so.
                _ => AgentLimits { id, ..Default::default() },
            })
            .collect(),
        quota,
        usage: history.await.unwrap_or_else(|_| Source::unavailable()),
    };
    // Same numbers the panel shows, for other local readers (the masa desk screen). Best effort.
    if let (Some(dir), Ok(bytes)) = (dirs::cache_dir(), serde_json::to_vec(&usage)) {
        let _ = write_atomic(&dir.join("docket/usage.json"), &bytes);
    }
    usage
}

fn on_path(names: &[&str]) -> bool {
    find_on_path(names).is_some()
}

fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let mut dirs = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local/bin"));
    }
    let suffix = if cfg!(windows) { ".exe" } else { "" };
    dirs.iter()
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| names.iter().map(move |name| dir.join(format!("{name}{suffix}"))))
        .find(|path| path.is_file())
}

fn installed_agents() -> Vec<&'static str> {
    let home = dirs::home_dir();
    let home_has = |dir: &str| home.as_ref().is_some_and(|home| home.join(dir).is_dir());
    [
        ("codex", codex_executable().is_some()),
        ("claude", on_path(&["claude"])),
        (
            "cursor",
            on_path(&["cursor", "cursor-agent"])
                || home_has(".cursor")
                || dirs::config_dir().is_some_and(|dir| dir.join("Cursor").is_dir()),
        ),
        ("antigravity", on_path(&["agy"]) || home_has(".gemini/antigravity-cli")),
        ("opencode", on_path(&["opencode"])),
        ("grok", on_path(&["grok"]) || home_has(".grok")),
    ]
    .into_iter()
    .filter_map(|(id, installed)| installed.then_some(id))
    .collect()
}

fn limit_window(used_percent: f64, resets_at: Option<i64>, observed_at: i64, span: i64, now: i64) -> Option<LimitWindow> {
    if !(0.0..=100.0).contains(&used_percent) {
        return None;
    }
    let resets_at = resets_at.filter(|time| *time > 0 && DateTime::from_timestamp(*time, 0).is_some());
    let stale = match resets_at {
        Some(reset) => reset <= now,
        None => now - observed_at >= span,
    };
    Some(LimitWindow { used_percent, resets_at, stale })
}

fn codex_limits(quota: Option<&Quota>, now: i64) -> AgentLimits {
    let mut limits = AgentLimits { id: "codex", ..Default::default() };
    let Some(quota) = quota else { return limits };
    limits.observed_at = Some(now);
    for (position, window) in [&quota.primary, &quota.secondary].into_iter().enumerate() {
        let Some(window) = window else { continue };
        // Codex reports the 5-hour window as primary and the weekly one as secondary.
        let (slot, span) = match (window.window_duration_mins, position) {
            (Some(300), _) | (None, 0) => (&mut limits.five_hour, 5 * HOUR),
            (Some(10080), _) | (None, 1) => (&mut limits.weekly, 7 * 24 * HOUR),
            // The free plan has a single 30-day window instead.
            (Some(minutes), _) if minutes > 10080 => {
                limits.period_name = Some(format!("{} days", minutes / 1440));
                (&mut limits.period, minutes as i64 * 60)
            }
            _ => continue,
        };
        *slot = limit_window(window.used_percent, window.resets_at, now, span, now);
    }
    limits
}

/// Reads the `{observed_at, five_hour, seven_day}` file the status-line reporters in
/// `integrations/` write; a missing or invalid file means "no data", never zero use.
fn file_limits(id: &'static str, now: i64) -> AgentLimits {
    let path = dirs::cache_dir().map(|dir| dir.join("docket").join(format!("{id}-limits.json")));
    let data = path.and_then(|path| {
        let mut data = Vec::new();
        File::open(path).ok()?.take(4097).read_to_end(&mut data).ok()?;
        (data.len() <= 4096).then_some(data)
    });
    parse_limits(id, data.as_deref(), now)
}

fn parse_limits(id: &'static str, data: Option<&[u8]>, now: i64) -> AgentLimits {
    let mut limits = AgentLimits { id, ..Default::default() };
    let Some(record) = data.and_then(|data| serde_json::from_slice::<Value>(data).ok()) else {
        return limits;
    };
    let Some(observed_at) = record["observed_at"].as_i64().filter(|time| *time > 0 && *time <= now + 60) else {
        return limits;
    };
    let window = |key: &str, span| {
        let window = &record[key];
        limit_window(window["used_percentage"].as_f64()?, window["resets_at"].as_i64(), observed_at, span, now)
    };
    limits.five_hour = window("five_hour", 5 * HOUR);
    limits.weekly = window("seven_day", 7 * 24 * HOUR);
    limits.period = window("period", 31 * 24 * HOUR);
    limits.period_name = limits.period.as_ref().and(record["period"]["name"].as_str()).and_then(|name| {
        let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
        (!name.trim().is_empty()).then_some(name)
    });
    limits.observed_at = Some(observed_at);
    limits
}

static GROK_LIMITS_FETCHED_AT: AtomicI64 = AtomicI64::new(i64::MIN);

/// `grok usage --json` asks Grok's background service, so it is slow (~3 s) and may fail:
/// run it at most every 5 minutes, success or not, and keep the last good reading on disk.
async fn refresh_grok_limits() {
    let now = Utc::now().timestamp();
    let last = GROK_LIMITS_FETCHED_AT.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 300
        || GROK_LIMITS_FETCHED_AT.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err()
    {
        return;
    }
    let Some(grok) = find_on_path(&["grok"]) else { return };
    let mut command = Command::new(grok);
    command
        .args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(8), command.output()).await else {
        return;
    };
    let Some(record) = output.status.success().then(|| grok_limits_record(&output.stdout, now)).flatten() else {
        return;
    };
    let Some(path) = dirs::cache_dir().map(|dir| dir.join("docket/grok-limits.json")) else { return };
    let _ = tauri::async_runtime::spawn_blocking(move || write_atomic(&path, record.to_string().as_bytes())).await;
}

/// Maps `grok usage --json` to the shared limits file; only the period window, never the plan or account.
fn grok_limits_record(stdout: &[u8], now: i64) -> Option<Value> {
    let usage: Value = serde_json::from_slice(stdout).ok()?;
    let used = usage["usedPercent"].as_f64().filter(|used| (0.0..=100.0).contains(used))?;
    if usage["status"].as_str() != Some("ok") {
        return None;
    }
    let resets_at = usage["resetsAt"]
        .as_str()
        .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
        .map(|time| time.timestamp());
    Some(json!({
        "observed_at": now,
        "five_hour": null,
        "seven_day": null,
        "period": {"used_percentage": used, "resets_at": resets_at, "name": usage["period"].as_str()},
    }))
}

static ANTIGRAVITY_LIMITS_FETCHED_AT: AtomicI64 = AtomicI64::new(i64::MIN);

/// `agy usage --json` answers without a running agy (~3 s), so Docket refreshes the same file the
/// Antigravity status line writes, at most every 5 minutes, and keeps the last good reading.
async fn refresh_antigravity_limits() {
    let now = Utc::now().timestamp();
    let last = ANTIGRAVITY_LIMITS_FETCHED_AT.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 300
        || ANTIGRAVITY_LIMITS_FETCHED_AT.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err()
    {
        return;
    }
    let Some(agy) = find_on_path(&["agy"]) else { return };
    let mut command = Command::new(agy);
    command
        .args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(10), command.output()).await else {
        return;
    };
    let Some(record) = output.status.success().then(|| antigravity_limits_record(&output.stdout, now)).flatten() else {
        return;
    };
    let Some(path) = dirs::cache_dir().map(|dir| dir.join("docket/antigravity-limits.json")) else { return };
    let _ = tauri::async_runtime::spawn_blocking(move || write_atomic(&path, record.to_string().as_bytes())).await;
}

/// Maps `agy usage --json` weekly buckets to the shared limits file. Groups have separate
/// allowances; the one with the least left is the one that stops work, so it is shown.
fn antigravity_limits_record(stdout: &[u8], now: i64) -> Option<Value> {
    let usage: Value = serde_json::from_slice(stdout).ok()?;
    let (remaining, reset) = usage["command"]["data"]["groups"]
        .as_array()?
        .iter()
        .filter_map(|group| group["buckets"].as_array())
        .flatten()
        .filter(|bucket| bucket["window"].as_str() == Some("weekly"))
        .filter_map(|bucket| {
            let remaining = bucket["remaining_fraction"].as_f64().filter(|value| (0.0..=1.0).contains(value))?;
            let reset = bucket["reset_time"].as_str().and_then(|time| DateTime::parse_from_rfc3339(time).ok());
            Some((remaining, reset.map(|time| time.timestamp())))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(json!({
        "observed_at": now,
        "five_hour": null,
        "seven_day": {"used_percentage": (1.0 - remaining) * 100.0, "resets_at": reset},
    }))
}

static OPENCODE_FREE_CACHE: std::sync::Mutex<Option<(i64, Option<OpenCodeFree>)>> = std::sync::Mutex::new(None);

/// Reads the OpenCode database at most once a minute; blocking, so call it off the async runtime.
fn cached_opencode_free() -> Option<OpenCodeFree> {
    let now = Utc::now().timestamp();
    let mut cache = OPENCODE_FREE_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, free)) = cache.as_ref().filter(|(at, _)| now - at < 60) {
        return free.clone();
    }
    let day_start = chrono::Local::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|midnight| midnight.and_local_timezone(chrono::Local).earliest())
        .map_or(now - 24 * HOUR, |midnight| midnight.timestamp());
    let free = dirs::data_dir().and_then(|dir| opencode_free(&dir.join("opencode/opencode.db"), day_start * 1000, now * 1000));
    *cache = Some((now, free.clone()));
    free
}

/// Free-tier facts from OpenCode's own message log. Read-only and only `session_message`;
/// a missing, locked or unreadable database is "no data", never zero use.
fn opencode_free(path: &Path, day_start_ms: i64, now_ms: i64) -> Option<OpenCodeFree> {
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_millis(250)).ok()?;
    let (hit_at, reset_at) = db
        .query_row(
            "SELECT time_created, time_created + json_extract(data, '$.error.retryAfterMs')
             FROM session_message
             WHERE type = 'assistant' AND json_extract(data, '$.error.type') = 'provider.free-limit'
             ORDER BY time_created DESC LIMIT 1",
            [],
            |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, Option<i64>>(1)?)),
        )
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok((None, None)),
            error => Err(error),
        })
        .ok()?;
    let (today_requests, today_tokens) = db
        .query_row(
            "SELECT count(*), coalesce(sum(
                    coalesce(json_extract(data, '$.tokens.input'), 0) + coalesce(json_extract(data, '$.tokens.output'), 0)
                  + coalesce(json_extract(data, '$.tokens.reasoning'), 0) + coalesce(json_extract(data, '$.tokens.cache.read'), 0)
                  + coalesce(json_extract(data, '$.tokens.cache.write'), 0)), 0)
             FROM session_message
             WHERE type = 'assistant' AND time_created >= ?1 AND json_extract(data, '$.model.providerID') = 'opencode'",
            [day_start_ms],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .ok()?;
    Some(OpenCodeFree {
        blocked_until: reset_at.filter(|reset| *reset > now_ms).map(|reset| reset / 1000),
        last_hit_at: hit_at.map(|time| time / 1000),
        today_requests: today_requests.max(0) as u64,
        today_tokens: today_tokens.max(0) as u64,
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().expect("cache file has a parent"))?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, bytes).and_then(|_| restrict_to_owner(&temporary)).and_then(|_| fs::rename(&temporary, path)).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

// Same owner-only mode as the files integrations/limits.mjs writes.
#[cfg(unix)]
fn restrict_to_owner(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn restrict_to_owner(_: &Path) -> std::io::Result<()> {
    Ok(())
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

type TokenObservation = (i64, u32, u64, u64);

struct History {
    points: Vec<HourPoint>,
    now: i64,
    seen: HashSet<TokenObservation>,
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
        let observation = (time, 0, total, last);
        if self.check_observation(observation, previous) {
            self.add_observation(observation, "gpt-test");
        }
    }

    fn check_observation(
        &mut self,
        (time, _, total, last): TokenObservation,
        previous: &mut Option<u64>,
    ) -> bool {
        let start = self.points[0].timestamp;
        let delta = match previous.replace(total) {
            Some(old) => total.checked_sub(old),
            None if total == last => Some(total),
            None => None,
        };
        if time < start || time > self.now || delta == Some(0) {
            return false;
        }
        if delta != Some(last) {
            self.incomplete = true;
            return false;
        }
        true
    }

    fn add_observation(&mut self, observation: TokenObservation, model: &str) {
        let (time, _, _, last) = observation;
        if self.seen.insert(observation) {
            self.add_tokens(time, last, model);
        }
    }

    fn add_tokens(&mut self, time: i64, count: u64, model: &str) {
        let start = self.points[0].timestamp;
        if time < start || time > self.now || count == 0 {
            return;
        }
        let bucket = &mut self.points[((time - start) / HOUR) as usize];
        match bucket.tokens.unwrap_or_default().checked_add(count) {
            Some(tokens) => {
                bucket.tokens = Some(tokens);
                if let Some(tokens) = bucket.models.get_mut(model) {
                    *tokens += count;
                } else {
                    bucket.models.insert(model.to_owned(), count);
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
    turn_id: Option<String>,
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
    let mut history = History::new(Utc::now().timestamp());
    if let Some(root) = codex_data_dir() {
        read_codex_history(&root, &mut history);
    }
    read_claude_history(&mut history);
    if let Some(path) = dirs::data_dir().map(|dir| dir.join("opencode/opencode.db")) {
        match path.try_exists() {
            Ok(false) => {}
            Ok(true) => {
                let result = rusqlite::Connection::open_with_flags(
                    path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .and_then(|db| read_opencode_messages(&db, &mut history));
                history.incomplete |= result.is_err();
            }
            Err(_) => history.incomplete = true,
        }
    }
    let grok_home = std::env::var_os("GROK_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| dirs::home_dir().map(|home| home.join(".grok")));
    if let Some(home) = grok_home {
        let sessions = home.join("agent-host/sessions");
        for (dir, data) in recent_session_files(&sessions, "usage.json", &mut history) {
            let fallback = fs::read_to_string(dir.join("grok-session-model")).ok();
            add_grok_usage(&data, fallback.as_deref().map(str::trim), &mut history);
        }
    }
    if let Some(home) = dirs::home_dir() {
        let brain = home.join(".gemini/antigravity-cli/brain");
        let transcript = ".system_generated/logs/transcript.jsonl";
        for (_, data) in recent_session_files(&brain, transcript, &mut history) {
            add_antigravity_usage(&data, &mut history);
        }
    }
    // Written by integrations/cursor/reporter.mjs at each Cursor `stop` hook.
    if let Some(path) = dirs::config_dir().map(|dir| dir.join("dev.mustafarikan.docket/cursor-usage.jsonl")) {
        let mut data = Vec::new();
        match File::open(path) {
            Ok(file) => match file.take(MAX_FILE_BYTES).read_to_end(&mut data) {
                Ok(_) => add_cursor_usage(&data, &mut history),
                Err(_) => history.incomplete = true,
            },
            Err(error) => history.incomplete |= error.kind() != std::io::ErrorKind::NotFound,
        }
    }
    history.source()
}

/// `<root>/<session>/<relative>` files touched since the chart window opened, with their session directory.
fn recent_session_files(root: &Path, relative: &str, history: &mut History) -> Vec<(PathBuf, Vec<u8>)> {
    let start = history.points[0].timestamp;
    let entries = match root.read_dir() {
        Ok(entries) => entries,
        Err(error) => {
            history.incomplete |= error.kind() != std::io::ErrorKind::NotFound;
            return Vec::new();
        }
    };
    let mut files = Vec::new();
    let mut remaining = MAX_SCAN_BYTES;
    for (index, entry) in entries.enumerate() {
        let Ok(entry) = entry.map(|entry| entry.path()) else {
            history.incomplete = true;
            continue;
        };
        if index >= MAX_ENTRIES {
            history.incomplete = true;
            break;
        }
        // A session without a usage file has used no tokens yet.
        let Ok(metadata) = fs::metadata(entry.join(relative)) else {
            continue;
        };
        let modified = metadata.modified().map(|time| DateTime::<Utc>::from(time).timestamp());
        if !metadata.is_file() || modified.is_ok_and(|time| time < start) {
            continue;
        }
        if metadata.len() > remaining.min(MAX_FILE_BYTES) {
            history.incomplete = true;
            continue;
        }
        let mut data = Vec::new();
        match File::open(entry.join(relative)).and_then(|file| file.take(MAX_FILE_BYTES).read_to_end(&mut data)) {
            Ok(read) => {
                remaining = remaining.saturating_sub(read as u64);
                files.push((entry, data));
            }
            Err(_) => history.incomplete = true,
        }
    }
    files
}

/// One JSON value per line; an unfinished last line is still being written and is skipped.
fn json_lines<T: serde::de::DeserializeOwned>(data: &[u8], history: &mut History) -> Vec<T> {
    let mut rows = Vec::new();
    let mut lines = data.split(|byte| *byte == b'\n').peekable();
    while let Some(line) = lines.next() {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match serde_json::from_slice(line) {
            Ok(row) => rows.push(row),
            Err(_) => history.incomplete |= lines.peek().is_some(),
        }
    }
    rows
}

fn usage_label(model: &str) -> Option<&str> {
    let model = model.trim();
    (!model.is_empty() && model.chars().count() <= 128 && !model.chars().any(char::is_control)).then_some(model)
}

/// Sum of the reported counters; `None` when none was reported or the sum overflows.
fn sum_counts(counts: &[Option<u64>]) -> Option<u64> {
    if counts.iter().all(Option::is_none) {
        return None;
    }
    counts.iter().flatten().try_fold(0u64, |total, count| total.checked_add(*count))
}

/// Grok `usage.json`: per-turn totals split by model; `totalTokens` is input (cache included) plus output.
fn add_grok_usage(data: &[u8], fallback_model: Option<&str>, history: &mut History) {
    let Ok(usage) = serde_json::from_slice::<Value>(data) else {
        history.incomplete = true;
        return;
    };
    for turn in usage["turns"].as_array().into_iter().flatten() {
        let Some(time) = turn["endedAt"]
            .as_str()
            .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
            .map(|time| time.timestamp())
        else {
            history.incomplete = true;
            continue;
        };
        match turn["modelUsage"].as_object().filter(|models| !models.is_empty()) {
            Some(models) => {
                for (model, counts) in models {
                    match (usage_label(model), counts["totalTokens"].as_u64()) {
                        (Some(model), Some(tokens)) => history.add_tokens(time, tokens, &format!("Grok · {model}")),
                        _ => history.incomplete = true,
                    }
                }
            }
            None => {
                let tokens = turn["totalTokens"].as_u64().unwrap_or(0);
                let model = turn["primaryModelId"].as_str().and_then(usage_label).or(fallback_model.and_then(usage_label));
                match model {
                    Some(model) => history.add_tokens(time, tokens, &format!("Grok · {model}")),
                    None => history.incomplete |= tokens > 0,
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct AntigravityStep {
    #[serde(rename = "type")]
    kind: Option<String>,
    step_index: Option<u64>,
    created_at: Option<String>,
    model: Option<String>,
    input_tokens: Option<u64>,
    cache_read_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

/// Antigravity transcript: each `PLANNER_RESPONSE` step is one model call; its input excludes cache reads.
fn add_antigravity_usage(data: &[u8], history: &mut History) {
    let mut steps = HashMap::new();
    for step in json_lines::<AntigravityStep>(data, history) {
        if step.kind.as_deref() != Some("PLANNER_RESPONSE") {
            continue;
        }
        let time = step.created_at.as_deref().and_then(|time| DateTime::parse_from_rfc3339(time).ok());
        let model = step.model.as_deref().and_then(usage_label).map(str::to_owned);
        let tokens = sum_counts(&[step.input_tokens, step.cache_read_tokens, step.output_tokens]);
        match (step.step_index, time, model, tokens) {
            (Some(index), Some(time), Some(model), Some(tokens)) => {
                steps.insert(index, (time.timestamp(), model, tokens));
            }
            _ => history.incomplete = true,
        }
    }
    for (time, model, tokens) in steps.into_values() {
        history.add_tokens(time, tokens, &format!("Antigravity · {model}"));
    }
}

#[derive(Deserialize)]
struct CursorUsage {
    generation_id: String,
    timestamp: i64,
    model: Option<String>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_tokens: Option<u64>,
    cache_write_tokens: Option<u64>,
}

fn add_cursor_usage(data: &[u8], history: &mut History) {
    let mut seen = HashSet::new();
    for row in json_lines::<CursorUsage>(data, history) {
        if !seen.insert(row.generation_id) {
            continue;
        }
        let counts = [row.input_tokens, row.output_tokens, row.cache_read_tokens, row.cache_write_tokens];
        let Some(tokens) = sum_counts(&counts) else {
            history.incomplete = true;
            continue;
        };
        let model = row.model.as_deref().and_then(usage_label).unwrap_or("unknown model");
        history.add_tokens(row.timestamp, tokens, &format!("Cursor · {model}"));
    }
}

fn read_claude_history(history: &mut History) {
    let Some(root) = crate::claude::projects_dir() else {
        return;
    };
    let mut files = Vec::new();
    let mut directories = vec![root];
    let mut entries = 0;
    'walk: while let Some(directory) = directories.pop() {
        let items = match directory.read_dir() {
            Ok(items) => items,
            Err(error) => {
                history.incomplete |= error.kind() != std::io::ErrorKind::NotFound;
                continue;
            }
        };
        for item in items {
            entries += 1;
            if entries > MAX_ENTRIES {
                history.incomplete = true;
                break 'walk;
            }
            let Ok(item) = item else {
                history.incomplete = true;
                continue;
            };
            let Ok(kind) = item.file_type() else {
                history.incomplete = true;
                continue;
            };
            if kind.is_dir() {
                directories.push(item.path());
            } else if kind.is_file()
                && item.path().extension().is_some_and(|extension| extension == "jsonl")
            {
                let modified = item.metadata().and_then(|meta| meta.modified());
                let modified = modified.map(|time| DateTime::<Utc>::from(time).timestamp());
                if modified.as_ref().is_ok_and(|time| *time >= history.points[0].timestamp) {
                    files.push((item.path(), modified.unwrap_or_default()));
                } else if modified.is_err() {
                    history.incomplete = true;
                }
            }
        }
    }
    files.sort_unstable_by_key(|(_, modified)| std::cmp::Reverse(*modified));

    let mut remaining = MAX_SCAN_BYTES;
    let mut messages = HashMap::<String, (i64, String, u64)>::new();
    'files: for (path, _) in files {
        if remaining == 0 {
            history.incomplete = true;
            break;
        }
        let Ok(file) = File::open(path) else {
            history.incomplete = true;
            continue;
        };
        let Ok(length) = file.metadata().map(|metadata| metadata.len()) else {
            history.incomplete = true;
            continue;
        };
        let limit = remaining.min(MAX_FILE_BYTES);
        if length > limit {
            history.incomplete = true;
        }
        let offset = length.saturating_sub(limit);
        let mut reader = BufReader::new(file);
        if offset > 0 {
            if reader.seek(SeekFrom::Start(offset - 1)).is_err() {
                history.incomplete = true;
                continue;
            }
            let mut previous = [0];
            if reader.read_exact(&mut previous).is_err()
                || reader.seek(SeekFrom::Start(offset)).is_err()
            {
                history.incomplete = true;
                continue;
            }
            if previous[0] != b'\n' {
                let mut discarded = Vec::new();
                if reader.read_until(b'\n', &mut discarded).is_err() {
                    history.incomplete = true;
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
                Ok(_) => {
                    if !line.ends_with(b"\n") || line.len() > MAX_CLAUDE_LINE_BYTES {
                        history.incomplete = true;
                        continue;
                    }
                    let Ok(record) = serde_json::from_slice::<Value>(&line) else {
                        history.incomplete = true;
                        continue;
                    };
                    let Some((key, observation)) = claude_observation(&record, history) else {
                        if has_positive_claude_usage(&record, history) {
                            history.incomplete = true;
                        }
                        continue;
                    };
                    match messages.get(&key) {
                        Some((time, _, tokens))
                            if *time > observation.0
                                || (*time == observation.0 && *tokens >= observation.2) => {}
                        _ => {
                            messages.insert(key, observation);
                        }
                    }
                    if messages.len() > MAX_ENTRIES {
                        history.incomplete = true;
                        break 'files;
                    }
                }
                Err(_) => {
                    history.incomplete = true;
                    break;
                }
            }
        }
        remaining = remaining.saturating_sub(length - offset);
    }
    for (_, (time, model, tokens)) in messages {
        history.add_tokens(time, tokens, &format!("Claude · {model}"));
    }
}

fn claude_observation(
    record: &Value,
    history: &History,
) -> Option<(String, (i64, String, u64))> {
    if record["type"].as_str()? != "assistant" {
        return None;
    }
    let message = record.get("message")?;
    let timestamp = DateTime::parse_from_rfc3339(record["timestamp"].as_str()?).ok()?;
    let time = timestamp.timestamp();
    if !(history.points[0].timestamp..=history.now).contains(&time) {
        return None;
    }
    let model = message["model"].as_str()?.trim();
    let id = message["id"].as_str()?.trim();
    if !crate::claude::valid_model(model) || id.is_empty() {
        return None;
    }
    let usage = message.get("usage")?;
    let mut found = false;
    let mut tokens = 0u64;
    for field in [
        "input_tokens",
        "output_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ] {
        if let Some(value) = usage.get(field) {
            let Some(value) = value.as_u64() else {
                return None;
            };
            let Some(total) = tokens.checked_add(value) else {
                return None;
            };
            found = true;
            tokens = total;
        }
    }
    if !found {
        return None;
    }
    Some((id.to_owned(), (time, model.to_owned(), tokens)))
}

fn has_positive_claude_usage(record: &Value, history: &History) -> bool {
    if record["type"].as_str() != Some("assistant")
        || !record["timestamp"]
            .as_str()
            .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
            .is_some_and(|time| {
                (history.points[0].timestamp..=history.now).contains(&time.timestamp())
            })
    {
        return false;
    }
    let Some(usage) = record.pointer("/message/usage") else {
        return false;
    };
    [
        "input_tokens",
        "output_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .iter()
    .any(|key| usage.get(key).is_some_and(|value| value.as_u64().unwrap_or(1) > 0))
        || !usage.is_object()
}

fn read_codex_history(root: &Path, history: &mut History) {
    let mut files = session_files(root, history.points[0].timestamp, &mut history.incomplete);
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
        match read_rollout_tail(&mut file, length, limit, history) {
            Ok(read) => remaining -= read,
            Err(_) => history.incomplete = true,
        }
    }
}

#[derive(Deserialize)]
struct OpenCodeTokens {
    input: u64,
    output: u64,
    reasoning: u64,
    cache: OpenCodeCacheTokens,
}

#[derive(Deserialize)]
struct OpenCodeCacheTokens {
    read: u64,
    write: u64,
}

fn read_opencode_messages(db: &rusqlite::Connection, history: &mut History) -> rusqlite::Result<()> {
    let start = history.points[0].timestamp * 1000;
    let end = (history.now + 1) * 1000;
    let mut statement = db.prepare(
        "SELECT json_extract(data, '$.model.id'),
                json_extract(data, '$.time.completed'),
                json_extract(data, '$.tokens')
         FROM session_message
         WHERE type = 'assistant' AND time_updated >= ?1 AND time_created < ?2
         LIMIT ?3",
    )?;
    let mut rows = statement.query(rusqlite::params![start, end, MAX_ENTRIES + 1])?;
    let mut entries = 0;
    while let Some(row) = rows.next()? {
        entries += 1;
        if entries > MAX_ENTRIES {
            history.incomplete = true;
            break;
        }
        let Some(completed) = row.get::<_, Option<i64>>(1)? else {
            continue;
        };
        if !(start..end).contains(&completed) {
            continue;
        }
        let Some(tokens) = row.get::<_, Option<String>>(2)? else {
            continue;
        };
        let Ok(tokens) = serde_json::from_str::<OpenCodeTokens>(&tokens) else {
            history.incomplete = true;
            continue;
        };
        let counts = [
            tokens.input,
            tokens.output,
            tokens.reasoning,
            tokens.cache.read,
            tokens.cache.write,
        ];
        let Some(total) = counts.into_iter().try_fold(0u64, u64::checked_add) else {
            history.incomplete = true;
            continue;
        };
        let model = row.get::<_, Option<String>>(0)?;
        let Some(model) = model.as_deref().map(str::trim).filter(|id| !id.is_empty()) else {
            history.incomplete |= total > 0;
            continue;
        };
        history.add_tokens(completed / 1000, total, &format!("OpenCode · {model}"));
    }
    Ok(())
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
    let mut model = None;
    let mut active_turn = None;
    let mut pending = HashMap::<String, Vec<TokenObservation>>::new();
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
            b"\"task_complete\"",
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
        let payload = record.payload;
        let matches_active_turn = match (&active_turn, &payload.turn_id) {
            (Some(active), Some(id)) => active == id,
            _ => true,
        };
        match (record.kind, payload.kind) {
            ("turn_context", _) => {
                let context_model = payload.model.filter(|model| !model.trim().is_empty());
                if let (Some(id), Some(name)) = (payload.turn_id, context_model.as_deref()) {
                    for observation in pending.remove(&id).into_iter().flatten() {
                        history.add_observation(observation, name);
                    }
                }
                if matches_active_turn {
                    model = context_model;
                }
                continue;
            }
            ("event_msg", "task_started") => {
                active_turn = payload.turn_id;
                model = None;
                continue;
            }
            ("event_msg", "task_complete") if matches_active_turn => {
                active_turn = None;
                model = None;
                continue;
            }
            ("event_msg", "token_count") => {}
            _ => continue,
        }
        let Some(info) = payload.info else {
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
        let observation = (
            time.timestamp(),
            time.timestamp_subsec_nanos(),
            info.total_token_usage.total_tokens,
            info.last_token_usage.total_tokens,
        );
        if !history.check_observation(observation, &mut previous) {
            continue;
        }
        if let Some(model) = model.as_deref() {
            history.add_observation(observation, model);
        } else if let Some(id) = &active_turn {
            pending.entry(id.clone()).or_default().push(observation);
        } else {
            history.incomplete = true;
        }
    }
    history.incomplete |= read == limit || !pending.is_empty();
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_file_marks_windows_past_their_reset_as_stale() {
        let data = br#"{"observed_at":1000,"five_hour":{"used_percentage":23.5,"resets_at":2000},"seven_day":{"used_percentage":41.2,"resets_at":900000}}"#;
        let current = parse_limits("claude", Some(data), 1500);
        assert_eq!(current.observed_at, Some(1000));
        assert_eq!(current.five_hour, Some(LimitWindow { used_percent: 23.5, resets_at: Some(2000), stale: false }));
        assert_eq!(current.weekly.as_ref().map(|w| w.stale), Some(false));
        let later = parse_limits("claude", Some(data), 2000);
        assert_eq!(later.five_hour.map(|w| w.stale), Some(true));
        assert_eq!(later.weekly.map(|w| w.stale), Some(false));
    }

    #[test]
    fn limits_file_missing_invalid_or_partial_is_no_data_not_zero() {
        let missing = parse_limits("claude", None, 10);
        assert!(missing.five_hour.is_none() && missing.weekly.is_none() && missing.observed_at.is_none());
        assert!(parse_limits("claude", Some(b"{not json"), 10).observed_at.is_none());
        let future = parse_limits("claude", Some(br#"{"observed_at":999999,"five_hour":{"used_percentage":1}}"#), 10);
        assert!(future.five_hour.is_none());
        let partial = parse_limits(
            "antigravity",
            Some(br#"{"observed_at":10,"five_hour":null,"seven_day":{"used_percentage":101}}"#),
            20,
        );
        assert_eq!(partial.observed_at, Some(10));
        assert!(partial.five_hour.is_none() && partial.weekly.is_none());
        // Without a reset time, a reading older than its window can no longer be current.
        let no_reset = parse_limits("claude", Some(br#"{"observed_at":10,"five_hour":{"used_percentage":5}}"#), 10 + 5 * HOUR);
        assert_eq!(no_reset.five_hour.map(|w| w.stale), Some(true));
    }

    #[test]
    fn grok_usage_maps_to_one_period_window_without_inventing_values() {
        let ok = br#"{"status":"ok","plan":"Free","period":null,"usedPercent":11.0,"resetsAt":"2026-12-19T07:20:51Z","payAsYouGo":{"mode":"disabled"},"partialFailure":null}"#;
        let record = grok_limits_record(ok, 100).unwrap();
        assert!(!record.to_string().contains("Free"));
        let bytes = record.to_string();
        let limits = parse_limits("grok", Some(bytes.as_bytes()), 100);
        assert_eq!(limits.period, Some(LimitWindow { used_percent: 11.0, resets_at: Some(1797664851), stale: false }));
        assert!(limits.period_name.is_none() && limits.five_hour.is_none() && limits.weekly.is_none());
        let named = grok_limits_record(br#"{"status":"ok","period":"monthly","usedPercent":0,"resetsAt":null}"#, 100).unwrap();
        assert_eq!(parse_limits("grok", Some(named.to_string().as_bytes()), 100).period_name.as_deref(), Some("monthly"));
        assert!(grok_limits_record(br#"{"status":"error","usedPercent":11}"#, 100).is_none());
        assert!(grok_limits_record(br#"{"status":"ok","usedPercent":null}"#, 100).is_none());
        assert!(grok_limits_record(b"Usage limits are managed by your team.", 100).is_none());
    }

    #[test]
    fn antigravity_usage_maps_tightest_weekly_bucket_to_the_shared_file() {
        let stdout = br#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
            {"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.75,"reset_time":"1970-01-01T00:16:40Z"}]},
            {"name":"Other","buckets":[{"id":"x","window":"weekly","remaining_fraction":0.4,"reset_time":null},
                                       {"id":"d","window":"daily","remaining_fraction":0.1}]}]}}}"#;
        let record = antigravity_limits_record(stdout, 100).unwrap();
        let limits = parse_limits("antigravity", Some(record.to_string().as_bytes()), 100);
        let weekly = limits.weekly.unwrap();
        assert!((weekly.used_percent - 60.0).abs() < 1e-9);
        assert_eq!(weekly.resets_at, None);
        assert!(limits.five_hour.is_none());

        let one = br#"{"command":{"data":{"groups":[{"buckets":[{"window":"weekly","remaining_fraction":0.5573,"reset_time":"1970-01-01T00:16:40Z"}]}]}}}"#;
        let record = antigravity_limits_record(one, 100).unwrap();
        assert_eq!(parse_limits("antigravity", Some(record.to_string().as_bytes()), 100).weekly.unwrap().resets_at, Some(1000));
        assert!(antigravity_limits_record(br#"{"command":{"data":{"groups":[]}}}"#, 100).is_none());
        assert!(antigravity_limits_record(br#"{"command":{"data":{"groups":[{"buckets":[{"window":"weekly","remaining_fraction":1.5}]}]}}}"#, 100).is_none());
        assert!(antigravity_limits_record(b"not json", 100).is_none());
    }

    fn opencode_db(dir: &Path, rows: &[(&str, i64, Value)]) -> PathBuf {
        let path = dir.join("opencode.db");
        let _ = fs::remove_file(&path);
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE session_message (id TEXT, session_id TEXT, type TEXT, seq INTEGER, time_created INTEGER, time_updated INTEGER, data TEXT);").unwrap();
        for (kind, created, data) in rows {
            db.execute(
                "INSERT INTO session_message VALUES ('m', 's', ?1, 0, ?2, ?2, ?3)",
                rusqlite::params![kind, created, data.to_string()],
            )
            .unwrap();
        }
        path
    }

    #[test]
    fn opencode_free_limit_reads_reset_and_todays_use_without_inventing_values() {
        let dir = std::env::temp_dir().join(format!("docket-opencode-free-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let free = |model: &str| json!({"model": {"id": model, "providerID": "opencode"},
            "tokens": {"input": 10, "output": 4, "reasoning": 3, "cache": {"read": 20, "write": 2}}});
        let hit = |retry: i64| json!({"model": {"id": "a-free", "providerID": "opencode"},
            "error": {"type": "provider.free-limit", "status": 429, "retryAfterMs": retry}});
        let day = 1_000_000;

        // Future reset: still blocked; old usage and other providers are not today's free use.
        let path = opencode_db(&dir, &[
            ("assistant", day - 1, free("old")),
            ("assistant", day + 10, free("a-free")),
            ("assistant", day + 20, json!({"model": {"providerID": "anthropic"}, "tokens": {"input": 99}})),
            ("user", day + 30, free("a-free")),
            ("assistant", day + 40_000, hit(60_000)),
        ]);
        let result = opencode_free(&path, day, day + 50_000).unwrap();
        assert_eq!(result, OpenCodeFree { blocked_until: Some((day + 100_000) / 1000), last_hit_at: Some((day + 40_000) / 1000), today_requests: 2, today_tokens: 39 });

        // Past reset: not blocked, but the last hit is kept.
        let result = opencode_free(&path, day, day + 200_000).unwrap();
        assert_eq!(result.blocked_until, None);
        assert_eq!(result.last_hit_at, Some((day + 40_000) / 1000));

        // No errors at all.
        let path = opencode_db(&dir, &[("assistant", day + 10, free("a-free"))]);
        assert_eq!(opencode_free(&path, day, day + 50_000), Some(OpenCodeFree { today_requests: 1, today_tokens: 39, ..Default::default() }));

        // Missing database is no data, and opening read-only must not create it.
        let missing = dir.join("missing.db");
        assert_eq!(opencode_free(&missing, day, day + 50_000), None);
        assert!(!missing.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_quota_maps_windows_by_duration() {
        let quota = Quota {
            primary: Some(QuotaWindow { used_percent: 10.0, window_duration_mins: Some(10080), resets_at: Some(50) }),
            secondary: Some(QuotaWindow { used_percent: 20.0, window_duration_mins: Some(300), resets_at: Some(200) }),
        };
        let limits = codex_limits(Some(&quota), 100);
        assert_eq!(limits.five_hour, Some(LimitWindow { used_percent: 20.0, resets_at: Some(200), stale: false }));
        assert_eq!(limits.weekly.map(|w| w.stale), Some(true));
        assert!(codex_limits(None, 100).observed_at.is_none());

        let free = Quota {
            primary: Some(QuotaWindow { used_percent: 30.0, window_duration_mins: Some(43200), resets_at: Some(200) }),
            secondary: None,
        };
        let limits = codex_limits(Some(&free), 100);
        assert_eq!(limits.period, Some(LimitWindow { used_percent: 30.0, resets_at: Some(200), stale: false }));
        assert_eq!(limits.period_name.as_deref(), Some("30 days"));
        assert!(limits.five_hour.is_none() && limits.weekly.is_none());
    }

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
        let context = json!({
            "type": "turn_context", "timestamp": "1970-01-01T23:59:58Z",
            "payload": {"model": "gpt-test"}
        });
        let log = format!(
            "{context}\n{}\n{}\n{{\"incomplete\":",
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
    fn attributes_usage_to_the_matching_turn_when_its_model_arrives_later() {
        let mut history = History::new(3612);
        let event = |second, kind, payload| {
            json!({
                "timestamp": format!("1970-01-01T01:00:{second:02}Z"),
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
            event(6, "event_msg", json!({"type":"task_started", "turn_id":"late"})),
            tokens(7, 17, 7),
            event(8, "event_msg", json!({"type":"task_started", "turn_id":"next"})),
            event(9, "turn_context", json!({"turn_id":"late", "model":"gpt-late"})),
            tokens(10, 21, 4),
            event(11, "turn_context", json!({"turn_id":"next", "model":"gpt-next"})),
        ];
        let log: String = records.iter().map(|record| format!("{record}\n")).collect();
        read_rollout(log.as_bytes(), 4096, false, false, &mut history);
        let point = &history.points[23];
        assert_eq!(point.tokens, Some(19));
        assert_eq!(
            point.models,
            BTreeMap::from([
                ("gpt-a".into(), 3),
                ("gpt-b".into(), 5),
                ("gpt-late".into(), 7),
                ("gpt-next".into(), 4),
            ])
        );
        assert!(history.incomplete);
    }

    #[test]
    fn reads_opencode_usage_from_completed_assistant_messages_by_model() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE session_message (
                type TEXT, time_created INTEGER, time_updated INTEGER, data TEXT
            );",
        )
        .unwrap();
        let insert = |kind, created, completed: Option<i64>, model, tokens| {
            db.execute(
                "INSERT INTO session_message VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    kind,
                    created,
                    completed.unwrap_or(created),
                    json!({
                        "model": {"id": model},
                        "time": {"completed": completed},
                        "tokens": tokens
                    })
                    .to_string()
                ],
            )
            .unwrap();
        };
        let tokens = json!({
            "input": 10, "output": 4, "reasoning": 3, "cache": {"read": 20, "write": 2}
        });
        let now = 86_405;
        let start = 3600 * 1000;
        insert("assistant", start - 2, Some(start + 1), "model-a", tokens.clone());
        insert("assistant", start + 2, Some(start + 3), "model-b", tokens.clone());
        insert("assistant", start + 4, None, "unfinished", Value::Null);
        insert("user", start + 5, Some(start + 6), "ignored", tokens.clone());
        insert("assistant", start - 10, Some(start - 1), "old", tokens);

        let mut history = History::new(now);
        history.add(start / 1000, 2, 2, &mut None);
        read_opencode_messages(&db, &mut history).unwrap();

        assert_eq!(history.points[0].tokens, Some(80));
        assert_eq!(
            history.points[0].models,
            BTreeMap::from([
                ("gpt-test".into(), 2),
                ("OpenCode · model-a".into(), 39),
                ("OpenCode · model-b".into(), 39),
            ])
        );
        assert!(!history.incomplete);
    }

    #[test]
    fn reads_model_and_token_usage_from_claude_assistant_transcript_metadata() {
        let history = History::new(7200);
        let record = json!({
            "type": "assistant",
            "sessionId": "session-a",
            "timestamp": "1970-01-01T01:00:01.000Z",
            "message": {
                "id": "msg-a",
                "model": "claude-sonnet-4-6",
                "usage": {
                    "input_tokens": 11,
                    "output_tokens": 7,
                    "cache_creation_input_tokens": 3,
                    "cache_read_input_tokens": 5
                }
            }
        });

        assert_eq!(
            claude_observation(&record, &history),
            Some(("msg-a".into(), (3601, "claude-sonnet-4-6".into(), 26)))
        );
    }

    #[test]
    fn bounded_tail_keeps_recent_observations_without_counting_its_baseline() {
        let mut history = History::new(3600);
        let row = |total, last| {
            format!(
                "{{\"type\":\"event_msg\",\"timestamp\":\"1970-01-01T01:00:00Z\",\"payload\":{{\"type\":\"token_count\",\"info\":{{\"total_token_usage\":{{\"total_tokens\":{total}}},\"last_token_usage\":{{\"total_tokens\":{last}}}}}}}}}\n"
            )
        };
        let context = json!({
            "type": "turn_context", "timestamp": "1970-01-01T00:59:59Z",
            "payload": {"model": "gpt-test"}
        });
        let data = format!("truncated-prefix\n{context}\n{}{}", row(10, 10), row(14, 4));
        let len = data.len() as u64;
        assert_eq!(
            read_rollout_tail(std::io::Cursor::new(data), len, len - 5, &mut history).unwrap(),
            len - 5
        );
        assert_eq!(history.points[23].tokens, Some(4));
        assert!(history.incomplete);
    }

    // The 24-hour window ending at 1970-01-02 00:00 UTC opens at 01:00 on day 0.
    fn window() -> History {
        History::new(BUCKET_COUNT as i64 * 3600 + 5)
    }

    #[test]
    fn reads_grok_turn_usage_by_model_with_session_model_fallback() {
        let mut history = window();
        let usage = json!({
            "session": {"totalTokens": 999},
            "turns": [
                {"endedAt": "1970-01-01T01:10:00Z", "totalTokens": 30, "modelUsage": {
                    "grok-4.7": {"totalTokens": 20}, "grok-code": {"totalTokens": 10}}},
                {"endedAt": "1970-01-01T02:30:00+00:00", "totalTokens": 7, "primaryModelId": "", "modelUsage": {}},
                {"endedAt": "1970-01-01T00:10:00Z", "modelUsage": {"grok-4.7": {"totalTokens": 50}}}
            ]
        });
        add_grok_usage(usage.to_string().as_bytes(), Some("grok-4.7"), &mut history);
        assert_eq!(history.points[0].tokens, Some(30));
        assert_eq!(
            history.points[0].models,
            BTreeMap::from([("Grok · grok-4.7".into(), 20), ("Grok · grok-code".into(), 10)])
        );
        assert_eq!(history.points[1].models, BTreeMap::from([("Grok · grok-4.7".into(), 7)]));
        assert!(!history.incomplete, "session totals and turns before the window are not errors");

        add_grok_usage(br#"{"turns":[{"endedAt":"1970-01-01T01:10:00Z","totalTokens":5}]}"#, None, &mut history);
        assert!(history.incomplete, "tokens without any model are not attributed");
        assert_eq!(history.points[0].tokens, Some(30));
    }

    #[test]
    fn reads_antigravity_planner_steps_once_and_skips_an_unfinished_line() {
        let mut history = window();
        let step = |index: u64, time: &str, input: u64| {
            json!({"step_index": index, "type": "PLANNER_RESPONSE", "status": "DONE", "created_at": time,
                "model": "gemini-x", "input_tokens": input, "cache_read_tokens": 100, "output_tokens": 5,
                "content": "private"}).to_string()
        };
        let transcript = [
            json!({"step_index": 0, "type": "USER_INPUT", "created_at": "1970-01-01T01:00:00Z", "content": "private"}).to_string(),
            step(1, "1970-01-01T01:20:00Z", 10),
            step(1, "1970-01-01T01:20:00Z", 10),
            step(3, "1970-01-01T02:05:00Z", 20),
            "{\"step_index\":4,\"type\":\"PLANNER".to_owned(),
        ]
        .join("\n");
        add_antigravity_usage(transcript.as_bytes(), &mut history);
        assert_eq!(history.points[0].models, BTreeMap::from([("Antigravity · gemini-x".into(), 115)]));
        assert_eq!(history.points[1].models, BTreeMap::from([("Antigravity · gemini-x".into(), 125)]));
        assert!(!history.incomplete);

        add_antigravity_usage(b"{broken\n{}\n", &mut history);
        assert!(history.incomplete, "a broken complete line is reported");
    }

    #[test]
    fn reads_cursor_stop_records_deduplicated_by_generation() {
        let mut history = window();
        let row = |id: &str, time: i64, model: Option<&str>| {
            json!({"generation_id": id, "timestamp": time, "model": model,
                "input_tokens": 10, "output_tokens": 4, "cache_read_tokens": 20, "cache_write_tokens": 1}).to_string()
        };
        let file = [
            row("g1", 3700, Some("claude-4.5-sonnet")),
            row("g1", 3700, Some("claude-4.5-sonnet")),
            row("g2", 7300, None),
            json!({"generation_id": "g3", "timestamp": 3700, "model": "x"}).to_string(),
            String::new(),
        ]
        .join("\n");
        add_cursor_usage(file.as_bytes(), &mut history);
        assert_eq!(history.points[0].models, BTreeMap::from([("Cursor · claude-4.5-sonnet".into(), 35)]));
        assert_eq!(history.points[1].models, BTreeMap::from([("Cursor · unknown model".into(), 35)]));
        assert!(history.incomplete, "a record without token counts is not shown as zero");
    }

    #[test]
    fn recent_session_files_skip_old_and_missing_usage_files() {
        let root = std::env::temp_dir().join(format!("docket-usage-{}-{}", std::process::id(), Utc::now().timestamp_nanos_opt().unwrap()));
        fs::create_dir_all(root.join("a")).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        fs::write(root.join("a/usage.json"), "{}").unwrap();
        let mut history = History::new(Utc::now().timestamp());
        let files = recent_session_files(&root, "usage.json", &mut history);
        assert_eq!(files, vec![(root.join("a"), b"{}".to_vec())]);
        let mut future = History::new(Utc::now().timestamp() + 48 * 3600);
        assert!(recent_session_files(&root, "usage.json", &mut future).is_empty());
        assert!(recent_session_files(&root.join("absent"), "usage.json", &mut future).is_empty());
        assert!(!history.incomplete && !future.incomplete);
        fs::remove_dir_all(root).unwrap();
    }
}
