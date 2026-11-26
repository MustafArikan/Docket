use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::{io::AsyncReadExt, process::Command, sync::Mutex};

use crate::{
    codex_live::{CodexLive, CompactStatus},
    opencode::{OpenCode, PermissionReply},
};

const SETTINGS_FILE: &str = "live-providers.json";

#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    codex_socket: String,
    open_code_url: String,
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
                message: "Bağlı".into(),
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
        .map_err(|_| "Bağlantı ayarları klasörü bulunamadı.".to_owned())
}

impl LiveProviders {
    pub fn load(app: &AppHandle) -> Self {
        let settings = settings_path(app)
            .ok()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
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
            return Err("Ayarlar’dan yerel OpenCode sunucu adresini gir.".into());
        }
        OpenCode::new(&self.settings.open_code_url)
    }

    fn open_code_id(&self, raw: &str) -> String {
        format!("{}:{raw}", self.revision)
    }

    fn parse_open_code_id<'a>(&self, id: &'a str) -> Result<&'a str, String> {
        let Some((revision, raw)) = id.split_once(':') else {
            return Err("Geçersiz OpenCode istek kimliği.".into());
        };
        if revision.parse::<u64>() != Ok(self.revision) || raw.is_empty() {
            return Err("OpenCode bağlantısı değişti. Paneli yenile.".into());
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
        return Err("Codex soketi için tam dosya yolunu gir.".into());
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
        .map_err(|_| "Sağlayıcı ayarları kaydedilemedi.".to_owned())?;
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
    let (codex, open_code, claude) = futures_util::join!(
        read_codex(&state.codex, &connection.settings),
        read_open_code(&connection),
        read_claude(),
    );
    let mut snapshot = LiveSnapshot::default();
    for (id, result) in [
        ("codex", codex),
        ("opencode", open_code),
        ("claude", claude),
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
    for id in ["gemini", "antigravity"] {
        snapshot.providers.push(Provider::status(
            id,
            Some("Canlı oturum bağlantısı henüz desteklenmiyor.".into()),
        ));
    }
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

fn codex_session_id(connection: &str, thread: &str) -> String {
    format!("{connection}:{thread}")
}

fn parse_codex_session_id(id: &str) -> Result<(&str, &str), String> {
    id.split_once(':')
        .ok_or_else(|| "Geçersiz Codex oturum kimliği.".to_owned())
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
        _ => return Err("Geçersiz onay kararı.".into()),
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
                .ok_or_else(|| "Bu onay isteği artık beklemiyor.".to_owned())?;
            let response = if accept {
                PermissionReply::Once
            } else {
                PermissionReply::Reject
            };
            client.reply(&approval.session_id, request, response).await
        }
        _ => Err("Bu sağlayıcı onay yanıtı desteklemiyor.".into()),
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
        _ => Err("Bu sağlayıcı compact desteklemiyor.".into()),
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
        .ok_or_else(|| "Codex bağlantısı yok.".to_owned())?;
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
            message: session
                .compact_status
                .map(|status| match status {
                    CompactStatus::Requested => "Compact sürüyor",
                    CompactStatus::Completed => "Compact tamamlandı",
                    CompactStatus::Failed => "Compact başarısız",
                    CompactStatus::Unconfirmed => "Compact sonucu doğrulanamadı",
                })
                .or_else(|| (session.status == "idle").then_some("Boşta")),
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
                "Komut onayı".into()
            } else {
                "Dosya değişikliği onayı".into()
            },
            command: approval.command,
            reason: approval.reason,
            cwd: approval.cwd,
            resource: None,
        })
        .collect();
    Ok((sessions, approvals))
}

async fn read_claude() -> Result<ProviderRows, String> {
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
    let unavailable = || "Claude Code açık oturum listesi okunamadı.".to_owned();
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
        let max_bytes = 1_048_576;
        (&mut stdout)
            .take(max_bytes + 1)
            .read_to_end(&mut data)
            .await
            .ok()?;
        if data.len() as u64 > max_bytes || !child.wait().await.ok()?.success() {
            return None;
        }
        Some(data)
    })
    .await
    .ok()
    .flatten()
    .ok_or_else(unavailable)?;
    Ok((
        claude_sessions(&output).ok_or_else(unavailable)?,
        Vec::new(),
    ))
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
    }

    let rows: Vec<Row> = serde_json::from_slice(output).ok()?;
    Some(
        rows.into_iter()
            .filter_map(|row| {
                let status = match row.status.as_deref()? {
                    "idle" => Some("Boşta"),
                    "waiting" => Some("Bekliyor"),
                    "busy" => None,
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
                    provider: "claude",
                    title: row
                        .name
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or_else(|| "Claude Code oturumu".into()),
                    project,
                    model: None,
                    updated_at: row.started_at / 1000,
                    can_compact: false,
                    context_percent: None,
                    message: status,
                })
            })
            .collect(),
    )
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
        })
        .collect();
    Ok((sessions, approvals))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_idle_process_remains_visible_without_completed_sessions() {
        let sessions = claude_sessions(br#"[
            {"pid":321,"sessionId":"one","cwd":"/work/docket","name":"UI","status":"idle","startedAt":123000},
            {"sessionId":"two","cwd":"/work/docket","status":"completed","startedAt":124000}
        ]"#).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, "321:one");
        assert_eq!(sessions[0].message, Some("Boşta"));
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
