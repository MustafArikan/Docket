use std::{
    fs,
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

use crate::{
    claude,
    codex_live::{CodexLive, CompactStatus},
    opencode::{OpenCode, PermissionReply},
};

mod antigravity;
pub mod approvals;
mod cursor;
mod grok;
mod terminal;

const SETTINGS_FILE: &str = "live-providers.json";

#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    codex_socket: String,
    open_code_url: String,
    approval_scope: approvals::Scope,
}

#[derive(Default)]
pub struct LiveProviders {
    codex: CodexLive,
    connection: Mutex<Connection>,
}

#[derive(Default)]
struct Connection {
    settings: Settings,
    revision: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    id: String,
    provider: &'static str,
    title: String,
    project: Option<String>,
    model: Option<String>,
    updated_at: i64,
    can_compact: bool,
    context_percent: Option<f64>,
    message: Option<&'static str>,
    /// The agent's own process, for finding its tmux pane; never sent to the UI.
    #[serde(skip)]
    pid: Option<u32>,
    /// `/compact` can be typed into the agent's tmux pane.
    terminal_compact: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Approval {
    id: String,
    session_id: String,
    provider: &'static str,
    title: String,
    command: Option<String>,
    reason: Option<String>,
    cwd: Option<String>,
    resource: Option<String>,
    can_accept: bool,
}

#[derive(Serialize)]
struct Provider {
    id: &'static str,
    status: &'static str,
    message: String,
}

impl Provider {
    fn status(id: &'static str, error: Option<String>) -> Self {
        match error {
            Some(message) => Self {
                id,
                status: "unavailable",
                message,
            },
            None => Self {
                id,
                status: "available",
                message: "Connected".into(),
            },
        }
    }
}

#[derive(Default, Serialize)]
pub struct LiveSnapshot {
    sessions: Vec<Session>,
    approvals: Vec<Approval>,
    providers: Vec<Provider>,
    status: &'static str,
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join(SETTINGS_FILE))
        .map_err(|_| "Connection settings directory not found.".to_owned())
}

impl LiveProviders {
    pub fn load(app: &AppHandle) -> Self {
        let settings: Settings = settings_path(app)
            .ok()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        approvals::set_scope(settings.approval_scope);
        Self {
            connection: Mutex::new(Connection {
                settings,
                revision: 0,
            }),
            ..Self::default()
        }
    }
}

impl Connection {
    fn open_code(&self) -> Result<OpenCode, String> {
        if self.settings.open_code_url.is_empty() {
            return Err("No local OpenCode server found.".into());
        }
        OpenCode::new(&self.settings.open_code_url)
    }

    fn open_code_id(&self, raw: &str) -> String {
        format!("{}:{raw}", self.revision)
    }

    fn parse_open_code_id<'a>(&self, id: &'a str) -> Result<&'a str, String> {
        let Some((revision, raw)) = id.split_once(':') else {
            return Err("Invalid OpenCode request ID.".into());
        };
        if revision.parse::<u64>() != Ok(self.revision) || raw.is_empty() {
            return Err("The OpenCode connection changed. Refresh the panel.".into());
        }
        Ok(raw)
    }
}

#[tauri::command]
pub async fn get_live_provider_settings(
    state: State<'_, LiveProviders>,
) -> Result<Settings, String> {
    Ok(state.connection.lock().await.settings.clone())
}

#[tauri::command]
pub async fn set_live_provider_settings(
    app: AppHandle,
    state: State<'_, LiveProviders>,
    mut settings: Settings,
) -> Result<(), String> {
    settings.codex_socket = settings.codex_socket.trim().to_owned();
    settings.open_code_url = settings.open_code_url.trim().to_owned();
    if !settings.codex_socket.is_empty()
        && !std::path::Path::new(&settings.codex_socket).is_absolute()
    {
        return Err("Enter the full path of the Codex socket.".into());
    }

    let mut connection = state.connection.lock().await;
    if settings == connection.settings {
        return Ok(());
    }
    let next = Connection {
        settings,
        revision: connection.revision + 1,
    };
    if !next.settings.open_code_url.is_empty() {
        next.open_code()?;
    }

    let path = settings_path(&app)?;
    let temporary = path.with_extension("tmp");
    let data = serde_json::to_vec_pretty(&next.settings).map_err(|e| e.to_string())?;
    fs::create_dir_all(path.parent().expect("app config file has a parent"))
        .and_then(|_| fs::write(&temporary, data))
        .and_then(|_| fs::rename(&temporary, &path))
        .map_err(|_| "Could not save provider settings.".to_owned())?;
    approvals::set_scope(next.settings.approval_scope);
    if next.settings.codex_socket != connection.settings.codex_socket {
        state.codex.disconnect().await;
    }
    *connection = next;
    Ok(())
}

#[tauri::command]
pub async fn get_live_provider_state(
    state: State<'_, LiveProviders>,
) -> Result<LiveSnapshot, String> {
    let connection = state.connection.lock().await;
    let (codex, open_code, claude, cursor, antigravity, grok) = futures_util::join!(
        read_codex(&state.codex, &connection.settings),
        read_open_code(&connection),
        read_claude(),
        read_cursor(),
        read_antigravity(),
        read_grok(),
    );
    let mut snapshot = LiveSnapshot::default();
    for (id, result) in [
        ("codex", codex),
        ("opencode", open_code),
        ("claude", claude),
        ("cursor", cursor),
        ("antigravity", antigravity),
        ("grok", grok),
    ] {
        match result {
            Ok((sessions, approvals)) => {
                snapshot.sessions.extend(sessions);
                snapshot.approvals.extend(approvals);
                snapshot.providers.push(Provider::status(id, None));
            }
            Err(error) => snapshot.providers.push(Provider::status(id, Some(error))),
        }
    }
    add_hook_approvals(&mut snapshot);
    mark_terminal_panes(&mut snapshot.sessions).await;
    snapshot.status = if snapshot.providers.iter().any(|p| p.status == "available") {
        "available"
    } else {
        "unavailable"
    };
    snapshot
        .sessions
        .sort_by_key(|session| std::cmp::Reverse(session.updated_at));
    Ok(snapshot)
}

/// Requests from hook-based agents (integrations/approvals.mjs), attached to their session row.
fn add_hook_approvals(snapshot: &mut LiveSnapshot) {
    for request in approvals::read_requests() {
        // Claude rows are "<pid>:<session_id>"; other hook providers use the raw session id.
        let session = snapshot.sessions.iter_mut().find(|session| {
            session.provider == request.provider
                && !request.session_id.is_empty()
                && (session.id == request.session_id
                    || session.id.split_once(':').is_some_and(|(_, raw)| raw == request.session_id))
        });
        let session_id = match session {
            Some(session) => {
                session.message = Some("Waiting for approval");
                session.id.clone()
            }
            None => request.session_id,
        };
        let shell = ["Bash", "Shell", "run_command", "run_terminal_command"];
        let (command, resource) = if shell.contains(&request.tool_name.as_str()) {
            (request.summary, None)
        } else {
            (None, request.summary)
        };
        snapshot.approvals.push(Approval {
            id: request.id,
            session_id,
            provider: request.provider,
            title: request.tool_name,
            command,
            reason: None,
            cwd: request.cwd,
            resource,
            can_accept: approvals::can_accept(request.provider),
        });
    }
}

async fn mark_terminal_panes(sessions: &mut [Session]) {
    if !sessions.iter().any(|session| session.pid.is_some()) {
        return;
    }
    let panes = terminal::list_panes().await;
    for session in sessions {
        session.terminal_compact = session
            .pid
            .is_some_and(|pid| terminal::find_pane(pid, &panes, terminal::parent_pid).is_some());
    }
}

/// The agent pid of an idle session with no pending approval; a busy prompt would queue or mangle `/compact`.
fn idle_terminal_session(snapshot: &LiveSnapshot, id: &str) -> Result<u32, String> {
    let session = snapshot
        .sessions
        .iter()
        .find(|session| session.id == id)
        .ok_or_else(|| "The session is no longer open.".to_owned())?;
    if session.message != Some("Idle") || snapshot.approvals.iter().any(|approval| approval.session_id == id) {
        return Err("The session is busy. Try again when it finishes.".into());
    }
    session
        .pid
        .ok_or_else(|| "Session terminal not found. Copy the /compact command instead.".to_owned())
}

/// Types `/compact` + Enter into the agent's tmux pane, resolved again here: the UI never names a pane.
#[tauri::command]
pub async fn send_compact_to_terminal(provider: String, id: String) -> Result<(), String> {
    let (sessions, _) = match provider.as_str() {
        "claude" => read_claude().await?,
        "grok" => read_grok().await?,
        "antigravity" => read_antigravity().await?,
        _ => return Err("This provider does not support compact from the terminal.".into()),
    };
    let mut snapshot = LiveSnapshot {
        sessions,
        ..LiveSnapshot::default()
    };
    add_hook_approvals(&mut snapshot);
    let pid = idle_terminal_session(&snapshot, &id)?;
    let pane = terminal::find_pane(pid, &terminal::list_panes().await, terminal::parent_pid)
        .ok_or_else(|| "The session is not running in a tmux pane. Copy the /compact command instead.".to_owned())?;
    terminal::send_compact(&pane).await
}

fn codex_session_id(connection: &str, thread: &str) -> String {
    format!("{connection}:{thread}")
}

fn parse_codex_session_id(id: &str) -> Result<(&str, &str), String> {
    id.split_once(':')
        .ok_or_else(|| "Invalid Codex session ID.".to_owned())
}

#[tauri::command]
pub async fn answer_live_approval(
    state: State<'_, LiveProviders>,
    provider: String,
    id: String,
    decision: String,
) -> Result<(), String> {
    let connection = state.connection.lock().await;
    let accept = match decision.as_str() {
        "accept" => true,
        "decline" => false,
        _ => return Err("Invalid approval decision.".into()),
    };
    match provider.as_str() {
        "codex" => state.codex.reply(&id, accept).await,
        "opencode" => {
            let request = connection.parse_open_code_id(&id)?;
            let client = connection.open_code()?;
            let approval = client
                .approvals()
                .await?
                .into_iter()
                .find(|approval| approval.id == request)
                .ok_or_else(|| "This approval request is no longer pending.".to_owned())?;
            let response = if accept {
                PermissionReply::Once
            } else {
                PermissionReply::Reject
            };
            client.reply(&approval.session_id, request, response).await
        }
        _ => approvals::answer(&provider, &id, accept),
    }
}

#[tauri::command]
pub async fn compact_live_session(
    state: State<'_, LiveProviders>,
    provider: String,
    id: String,
) -> Result<(), String> {
    let connection = state.connection.lock().await;
    match provider.as_str() {
        "codex" => {
            let (connection_id, thread_id) = parse_codex_session_id(&id)?;
            state.codex.compact(thread_id, connection_id).await
        }
        "opencode" => {
            connection
                .open_code()?
                .compact(connection.parse_open_code_id(&id)?)
                .await
        }
        _ => Err("This provider does not support compact.".into()),
    }
}

type ProviderRows = (Vec<Session>, Vec<Approval>);

async fn read_codex(codex: &CodexLive, settings: &Settings) -> Result<ProviderRows, String> {
    if !codex.snapshot().connected {
        let path = (!settings.codex_socket.is_empty()).then(|| settings.codex_socket.clone());
        codex.connect(path).await?;
    } else {
        codex.refresh().await;
    }
    let snapshot = codex.snapshot();
    if let Some(error) = snapshot.error {
        return Err(error);
    }
    let connection = snapshot
        .connection_id
        .ok_or_else(|| "Not connected to Codex.".to_owned())?;
    let sessions = snapshot
        .sessions
        .into_iter()
        .map(|session| Session {
            id: codex_session_id(&connection, &session.id),
            provider: "codex",
            title: session.title,
            project: session.project,
            model: session.model,
            updated_at: session.updated_at,
            can_compact: session.can_compact,
            context_percent: session.context_percent,
            pid: None,
            terminal_compact: false,
            message: session
                .compact_status
                .map(|status| match status {
                    CompactStatus::Requested => "Compacting",
                    CompactStatus::Completed => "Compact finished",
                    CompactStatus::Failed => "Compact failed",
                    CompactStatus::Unconfirmed => "Compact result unconfirmed",
                })
                .or_else(|| (session.status == "idle").then_some("Idle")),
        })
        .collect();
    let approvals = snapshot
        .approvals
        .into_iter()
        .map(|approval| Approval {
            id: approval.id,
            session_id: codex_session_id(&connection, &approval.thread_id),
            provider: "codex",
            title: if approval.kind == "command" {
                "Command approval".into()
            } else {
                "File change approval".into()
            },
            command: approval.command,
            reason: approval.reason,
            cwd: approval.cwd,
            resource: None,
            can_accept: true,
        })
        .collect();
    Ok((sessions, approvals))
}

async fn read_claude() -> Result<ProviderRows, String> {
    Ok((
        claude::read_sessions()
            .await?
            .into_iter()
            .map(|session| Session {
                id: session.id,
                provider: "claude",
                title: session.title,
                project: session.project,
                model: session.model,
                updated_at: session.updated_at,
                can_compact: false,
                context_percent: session.context_percent,
                message: Some(session.message),
                pid: Some(session.pid),
                terminal_compact: false,
            })
            .collect(),
        Vec::new(),
    ))
}

async fn read_cursor() -> Result<ProviderRows, String> {
    tokio::task::spawn_blocking(cursor::read_sessions)
        .await
        .map_err(|_| "Could not read Cursor session reports.".to_owned())?
        .map(|sessions| (sessions, Vec::new()))
}

async fn read_antigravity() -> Result<ProviderRows, String> {
    tokio::task::spawn_blocking(antigravity::read_sessions)
        .await
        .map_err(|_| "Could not read Antigravity session reports.".to_owned())?
        .map(|sessions| (sessions, Vec::new()))
}

async fn read_grok() -> Result<ProviderRows, String> {
    tokio::task::spawn_blocking(grok::read_sessions)
        .await
        .map_err(|_| "Could not read Grok sessions.".to_owned())?
        .map(|sessions| (sessions, Vec::new()))
}

async fn read_open_code(connection: &Connection) -> Result<ProviderRows, String> {
    let client = connection.open_code()?;
    let sessions: Vec<_> = client
        .sessions()
        .await?
        .into_iter()
        .map(|session| Session {
            id: connection.open_code_id(&session.id),
            provider: "opencode",
            title: session.title,
            project: session.project,
            model: session.model,
            updated_at: session.updated_at,
            can_compact: session.can_compact,
            context_percent: None,
            message: None,
            pid: None,
            terminal_compact: false,
        })
        .collect();
    let presence_enabled = client.presence_enabled().await;
    let approvals = client
        .approvals()
        .await?
        .into_iter()
        .filter(|approval| {
            !presence_enabled
                || sessions
                    .iter()
                    .any(|session| session.id == connection.open_code_id(&approval.session_id))
        })
        .map(|approval| Approval {
            id: connection.open_code_id(&approval.id),
            session_id: connection.open_code_id(&approval.session_id),
            provider: "opencode",
            title: approval.permission,
            command: approval.command,
            reason: None,
            cwd: None,
            resource: (!approval.patterns.is_empty()).then(|| approval.patterns.join(", ")),
            can_accept: true,
        })
        .collect();
    Ok((sessions, approvals))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_scope_persists_and_old_settings_default_to_all() {
        let old: Settings = serde_json::from_str(r#"{"codexSocket":"/s"}"#).unwrap();
        assert_eq!(old.approval_scope, approvals::Scope::All);
        let risky: Settings = serde_json::from_str(r#"{"approvalScope":"risky"}"#).unwrap();
        assert_eq!(risky.approval_scope, approvals::Scope::Risky);
        let saved = serde_json::to_string(&risky).unwrap();
        assert!(saved.contains(r#""approvalScope":"risky""#), "{saved}");
    }

    fn session(id: &str, message: Option<&'static str>, pid: Option<u32>) -> Session {
        Session {
            id: id.into(),
            provider: "claude",
            title: String::new(),
            project: None,
            model: None,
            updated_at: 0,
            can_compact: false,
            context_percent: None,
            message,
            pid,
            terminal_compact: true,
        }
    }

    #[test]
    fn terminal_compact_needs_an_idle_session_without_approvals() {
        let mut snapshot = LiveSnapshot {
            sessions: vec![
                session("idle", Some("Idle"), Some(10)),
                session("busy", Some("Working"), Some(11)),
                session("unknown", None, Some(12)),
                session("asking", Some("Idle"), Some(13)),
                session("no-pid", Some("Idle"), None),
            ],
            ..LiveSnapshot::default()
        };
        snapshot.approvals.push(Approval {
            id: "a".into(),
            session_id: "asking".into(),
            provider: "claude",
            title: "Bash".into(),
            command: None,
            reason: None,
            cwd: None,
            resource: None,
            can_accept: true,
        });
        assert_eq!(idle_terminal_session(&snapshot, "idle"), Ok(10));
        for id in ["busy", "unknown", "asking"] {
            assert_eq!(
                idle_terminal_session(&snapshot, id),
                Err("The session is busy. Try again when it finishes.".into()),
                "{id}"
            );
        }
        assert!(idle_terminal_session(&snapshot, "no-pid").is_err());
        assert_eq!(idle_terminal_session(&snapshot, "gone"), Err("The session is no longer open.".into()));
        assert!(serde_json::to_string(&snapshot.sessions[0]).unwrap().contains(r#""terminalCompact":true"#));
        assert!(!serde_json::to_string(&snapshot.sessions[0]).unwrap().contains("pid"));
    }

    #[test]
    fn old_open_code_ids_cannot_target_a_new_connection() {
        let old = Connection::default().open_code_id("per_123");
        let new = Connection {
            revision: 1,
            ..Connection::default()
        };
        assert!(new.parse_open_code_id(&old).is_err());
        assert_eq!(
            new.parse_open_code_id(&new.open_code_id("ses_123")),
            Ok("ses_123")
        );
    }
}
