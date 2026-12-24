use std::{
    collections::{HashMap, HashSet},
    fs,
    net::IpAddr,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use reqwest::{Client, Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const MAX_BODY: usize = 4 * 1024 * 1024;
const PRESENCE_TTL_MS: u128 = 8_000;
static PERMISSION_ACTION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static COMPACT_ACTION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub struct OpenCode {
    endpoint: Url,
    client: Client,
    credential: Option<(String, String)>,
    service_password: Option<String>,
    service_api: tokio::sync::OnceCell<bool>,
    presence_directory: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    pub project: Option<String>,
    pub status: String,
    pub updated_at: i64,
    pub can_compact: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub id: String,
    #[serde(rename(deserialize = "sessionID"))]
    pub session_id: String,
    #[serde(alias = "action")]
    pub permission: String,
    #[serde(alias = "resources")]
    pub patterns: Vec<String>,
    #[serde(default, alias = "save")]
    pub always: Vec<String>,
    #[serde(skip_deserializing)]
    pub command: Option<String>,
    #[serde(skip_serializing, default)]
    metadata: Value,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionReply {
    Once,
    Always,
    Reject,
}

#[derive(Deserialize)]
struct SessionRow {
    id: String,
    #[serde(default = "default_title")]
    title: String,
    model: Option<Value>,
    directory: Option<String>,
    location: Option<SessionLocation>,
    time: SessionTime,
}

fn default_title() -> String {
    "OpenCode session".into()
}

#[derive(Deserialize)]
struct SessionLocation {
    directory: String,
}

#[derive(Deserialize)]
struct ServiceData<T> {
    data: T,
}

fn service_password() -> Option<String> {
    #[derive(Deserialize)]
    struct Config {
        password: String,
    }
    let path = dirs::config_dir()?.join("opencode/service.json");
    let config: Config = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some(config.password).filter(|password| !password.is_empty())
}

#[derive(Deserialize)]
struct SessionTime {
    updated: i64,
    archived: Option<i64>,
}

#[derive(Deserialize)]
struct SessionStatus {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize, PartialEq)]
struct ServerInfo {
    pid: u32,
    hostname: Option<String>,
    urls: HashSet<String>,
    paths: ServerPaths,
}

#[derive(Deserialize, PartialEq)]
struct ServerPaths {
    tmp: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Presence {
    server: ServerInfo,
    session_id: String,
    observed_at: u128,
}

impl Presence {
    fn matches(&self, server: &ServerInfo, now: u128) -> bool {
        self.server == *server
            && now
                .checked_sub(self.observed_at)
                .is_some_and(|age| age < PRESENCE_TTL_MS)
            && valid_id(&self.session_id, "ses_")
    }
}

impl OpenCode {
    pub fn new(endpoint: &str) -> Result<Self, String> {
        let endpoint = loopback_url(endpoint)?;
        let credential = std::env::var("OPENCODE_SERVER_PASSWORD")
            .ok()
            .filter(|password| !password.is_empty())
            .map(|password| {
                (
                    std::env::var("OPENCODE_SERVER_USERNAME").unwrap_or_else(|_| "opencode".into()),
                    password,
                )
            });
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| "Could not set up the OpenCode connection.")?;
        Ok(Self {
            endpoint,
            client,
            service_password: credential.is_none().then(service_password).flatten(),
            service_api: tokio::sync::OnceCell::new(),
            presence_directory: dirs::config_dir()
                .map(|config| config.join("docket/opencode-presence")),
            credential,
        })
    }

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let url = self.endpoint.join(path).expect("static OpenCode path");
        let request = self.client.request(method, url);
        if let Some((username, password)) = &self.credential {
            return request.basic_auth(username, Some(password));
        }
        if path.starts_with("/api/") {
            if let Some(password) = &self.service_password {
                return request.basic_auth("opencode", Some(password));
            }
        }
        request
    }

    async fn send<T: serde::de::DeserializeOwned>(
        request: reqwest::RequestBuilder,
    ) -> Result<T, String> {
        let mut response = Self::response(request).await?;
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Could not read the OpenCode response.")?
        {
            if body.len().saturating_add(chunk.len()) > MAX_BODY {
                return Err("The OpenCode response is too large.".into());
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| "Unrecognized OpenCode server response.".into())
    }

    async fn response(request: reqwest::RequestBuilder) -> Result<reqwest::Response, String> {
        let response = request
            .send()
            .await
            .map_err(|_| "OpenCode did not respond.")?;
        if !response.status().is_success() {
            return Err(format!(
                "OpenCode returned HTTP {}.",
                response.status().as_u16()
            ));
        }
        Ok(response)
    }

    async fn uses_service_api(&self) -> Result<bool, String> {
        self.service_api
            .get_or_try_init(|| async {
                let response = Self::response(self.request(Method::GET, "/session/status")).await?;
                Ok(response
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok())
                    .is_some_and(|value| value.starts_with("text/html")))
            })
            .await
            .copied()
    }

    async fn statuses(&self) -> Result<HashMap<String, SessionStatus>, String> {
        if self.uses_service_api().await? {
            let result: ServiceData<_> =
                Self::send(self.request(Method::GET, "/api/session/active")).await?;
            return Ok(result.data);
        }
        Self::send(self.request(Method::GET, "/session/status")).await
    }

    pub async fn presence_enabled(&self) -> bool {
        self.presence_directory.as_deref().is_some_and(Path::is_dir)
            && self.uses_service_api().await.unwrap_or(false)
    }

    async fn present_sessions(&self, entries: fs::ReadDir) -> HashSet<String> {
        let reports: Vec<_> = entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .collect();
        if reports.is_empty() {
            return HashSet::new();
        }
        let Ok(server) = Self::send::<ServerInfo>(
            self.request(Method::GET, "/api/info")
                .timeout(Duration::from_secs(1)),
        )
        .await
        else {
            return HashSet::new();
        };
        let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return HashSet::new();
        };
        reports
            .into_iter()
            .filter_map(|entry| {
                use std::io::Read;
                let mut bytes = Vec::new();
                fs::File::open(entry.path())
                    .ok()?
                    .take(4097)
                    .read_to_end(&mut bytes)
                    .ok()?;
                if bytes.len() > 4096 {
                    return None;
                }
                let presence: Presence = serde_json::from_slice(&bytes).ok()?;
                presence
                    .matches(&server, now.as_millis())
                    .then_some(presence.session_id)
            })
            .collect()
    }

    pub async fn sessions(&self) -> Result<Vec<Session>, String> {
        let statuses = self.statuses().await?;
        let service = self.uses_service_api().await?;
        let mut ids = match self
            .presence_directory
            .as_deref()
            .filter(|path| service && path.is_dir())
        {
            Some(path) => match fs::read_dir(path) {
                Ok(entries) => self.present_sessions(entries).await.into_iter().collect(),
                Err(_) => Vec::new(),
            },
            None => statuses
                .keys()
                .filter(|id| valid_id(id, "ses_") && session_status(&statuses, id) != "unknown")
                .cloned()
                .collect::<Vec<_>>(),
        };
        ids.sort();
        // shortcut: cap concurrent metadata requests, add pagination if busy servers exceed 32 open sessions.
        let mut requests = tokio::task::JoinSet::new();
        for id in ids.into_iter().take(32) {
            let prefix = if service { "/api" } else { "" };
            let request = self.request(Method::GET, &format!("{prefix}/session/{id}"));
            requests.spawn(async move {
                let row = if service {
                    Self::send::<ServiceData<SessionRow>>(request)
                        .await
                        .map(|result| result.data)
                } else {
                    Self::send::<SessionRow>(request).await
                };
                (id, row)
            });
        }
        let mut sessions = Vec::new();
        while let Some(result) = requests.join_next().await {
            let Ok((id, Ok(row))) = result else { continue };
            if row.id != id || row.time.archived.is_some() || row.time.updated <= 0 {
                continue;
            }
            let status = session_status(&statuses, &id);
            let status = if service && !statuses.contains_key(&id) {
                "idle"
            } else {
                status
            };
            sessions.push(Session {
                status: status.to_owned(),
                can_compact: !service && status == "idle",
                id,
                title: row.title,
                model: row
                    .model
                    .as_ref()
                    .and_then(|model| model.get("id"))
                    .and_then(Value::as_str)
                    .filter(|id| !id.trim().is_empty())
                    .map(str::to_owned),
                project: row
                    .directory
                    .or_else(|| row.location.map(|location| location.directory))
                    .as_deref()
                    .and_then(|directory| Path::new(directory).file_name())
                    .and_then(|name| name.to_str())
                    .map(str::to_owned),
                updated_at: row.time.updated / 1000,
            });
        }
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_at));
        sessions.truncate(8);
        Ok(sessions)
    }

    pub async fn approvals(&self) -> Result<Vec<Approval>, String> {
        let approvals: Vec<Approval> = if self.uses_service_api().await? {
            Self::send::<ServiceData<_>>(self.request(Method::GET, "/api/permission/request"))
                .await?
                .data
        } else {
            Self::send(self.request(Method::GET, "/permission")).await?
        };
        Ok(approvals
            .into_iter()
            .filter_map(|mut request| {
                if !valid_id(&request.id, "per_") || !valid_id(&request.session_id, "ses_") {
                    return None;
                }
                request.command = request
                    .metadata
                    .get("command")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                Some(request)
            })
            .collect())
    }

    pub async fn reply(
        &self,
        session_id: &str,
        request_id: &str,
        response: PermissionReply,
    ) -> Result<(), String> {
        let _guard = PERMISSION_ACTION.lock().await;
        let approval = self
            .approvals()
            .await?
            .into_iter()
            .find(|approval| approval.id == request_id && approval.session_id == session_id)
            .ok_or("This permission request is no longer pending.")?;
        if matches!(response, PermissionReply::Always) && approval.always.is_empty() {
            return Err("OpenCode reported no permanent permission scope for this request.".into());
        }
        if self.uses_service_api().await? {
            let path = format!(
                "/api/session/{}/permission/{}/reply",
                approval.session_id, approval.id
            );
            Self::response(
                self.request(Method::POST, &path)
                    .json(&json!({"decision": response})),
            )
            .await?;
            return Ok(());
        }
        let accepted = Self::send::<bool>(
            self.request(Method::POST, &format!("/permission/{}/reply", approval.id))
                .json(&json!({"reply": response})),
        )
        .await?;
        accepted
            .then_some(())
            .ok_or("OpenCode did not accept the permission reply.".into())
    }

    pub async fn compact(&self, session_id: &str) -> Result<(), String> {
        if !valid_id(session_id, "ses_") {
            return Err("Invalid OpenCode session.".into());
        }
        let _guard = COMPACT_ACTION
            .try_lock()
            .map_err(|_| "An OpenCode summary is already pending.")?;
        if session_status(&self.statuses().await?, session_id) != "idle" {
            return Err("Only an open session that OpenCode reports as idle can be summarized.".into());
        }
        let session: SessionRow =
            Self::send(self.request(Method::GET, &format!("/session/{session_id}"))).await?;
        if session.id != session_id || session.time.archived.is_some() {
            return Err("This OpenCode session cannot be summarized.".into());
        }
        let messages: Vec<Value> = Self::send(self.request(
            Method::GET,
            &format!("/session/{session_id}/message?limit=20"),
        ))
        .await?;
        let model = messages
            .iter()
            .rev()
            .find_map(|message| {
                let info = message.get("info")?;
                (info.get("role")?.as_str()? == "user")
                    .then(|| info.get("model"))
                    .flatten()
            })
            .ok_or("No model found in the session's last user message.")?;
        let read_key = |field| {
            model
                .get(field)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        };
        let provider = read_key("providerID").ok_or("Unknown OpenCode provider.")?;
        let model = read_key("modelID").ok_or("Unknown OpenCode model.")?;
        let statuses = self.statuses().await?;
        if session_status(&statuses, session_id) != "idle"
            || self
                .approvals()
                .await?
                .iter()
                .any(|approval| approval.session_id == session_id)
        {
            return Err(
                "Wait until the session is idle and its permissions are answered before summarizing.".into(),
            );
        }
        let accepted = Self::send::<bool>(
            self.request(Method::POST, &format!("/session/{session_id}/summarize"))
                .timeout(Duration::from_secs(120))
                .json(&json!({"providerID": provider, "modelID": model})),
        )
        .await?;
        accepted
            .then_some(())
            .ok_or("OpenCode did not accept the summarize request.".into())
    }
}

fn loopback_url(endpoint: &str) -> Result<Url, String> {
    let error = || "The OpenCode address must be a local http:// address.".to_owned();
    let mut url = Url::parse(endpoint).map_err(|_| error())?;
    if url.scheme() != "http"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(error());
    }
    let host = url.host_str().ok_or_else(error)?;
    if host == "localhost" {
        url.set_host(Some("127.0.0.1")).map_err(|_| error())?;
    } else if !host
        .trim_matches(['[', ']'])
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
    {
        return Err(error());
    }
    Ok(url)
}

fn valid_id(id: &str, prefix: &str) -> bool {
    id.starts_with(prefix)
        && id.len() > prefix.len()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn session_status<'a>(statuses: &'a HashMap<String, SessionStatus>, id: &str) -> &'a str {
    match statuses.get(id).map(|status| status.kind.as_str()) {
        Some("idle") => "idle",
        Some("busy" | "running") => "busy",
        Some("retry") => "retry",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn endpoint_restricts_requests_to_a_loopback_origin() {
        assert!(loopback_url("http://127.0.0.1:4096").is_ok());
        assert!(loopback_url("http://[::1]:4096").is_ok());
        assert_eq!(
            loopback_url("http://localhost:4096").unwrap().host_str(),
            Some("127.0.0.1")
        );
        for url in [
            "http://192.168.0.1:4096",
            "http://localhost.example.test",
            "http://user:pass@localhost",
            "http://localhost/session",
            "http://localhost/?directory=other",
            "http://localhost/#fragment",
        ] {
            assert!(loopback_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn active_sessions_and_pending_approval_use_provider_state() {
        exercise_provider(false, false);
    }

    #[test]
    fn service_api_uses_running_sessions_and_session_scoped_reply() {
        exercise_provider(true, false);
    }

    #[test]
    fn service_presence_replaces_active_sessions_and_vanishes_on_close() {
        exercise_provider(true, true);
    }

    #[test]
    fn presence_requires_a_recent_report_from_the_same_service() {
        let server = json!({"pid":9,"urls":["http://127.0.0.1:4096"],"paths":{"tmp":"/tmp/oc"}});
        let report: Presence = serde_json::from_value(json!({
            "server": server,
            "sessionId": "ses_idle",
            "observedAt": 100_000
        }))
        .unwrap();
        assert!(report.matches(&report.server, 101_000));
        assert!(!report.matches(&report.server, 108_000));
        assert!(!report.matches(&report.server, 99_999));
        let mut other_url = server.clone();
        other_url["urls"] = json!(["http://127.0.0.1:4097"]);
        assert!(!report.matches(&serde_json::from_value(other_url).unwrap(), 101_000));
        let mut restarted = server;
        restarted["pid"] = json!(10);
        assert!(!report.matches(&serde_json::from_value(restarted).unwrap(), 101_000));
    }

    fn exercise_provider(service: bool, presence: bool) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let server_info =
            json!({"pid":9,"urls":[format!("http://{address}")],"paths":{"tmp":"/tmp/oc"}});
        let directory = presence.then(|| {
            let path = std::env::temp_dir().join(format!(
                "docket-test-{}-{}",
                std::process::id(),
                address.port()
            ));
            fs::create_dir(&path).unwrap();
            fs::write(
                path.join("tui.json"),
                json!({
                    "server":server_info,
                    "sessionId":"ses_active",
                    "observedAt":SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()
                })
                .to_string(),
            )
            .unwrap();
            path
        });
        let fixture = std::thread::spawn(move || {
            let statuses = json!({"ses_active":{"type":"busy"},"ses_unrecognized":{"type":"new"}});
            let mut responses = vec![(
                "GET /session/status",
                if service {
                    "<html></html>".into()
                } else {
                    statuses.to_string()
                },
            )];
            let mut session = json!({
                "id":"ses_active","title":"Active","directory":"/private/project",
                "time":{"updated":1700000000000i64}
            });
            let approval = if service {
                session.as_object_mut().unwrap().remove("directory");
                session["location"] = json!({"directory":"/private/project"});
                session["model"] = json!({"id":"claude-opus-4-7","providerID":"anthropic"});
                let executing = if presence { "ses_closed" } else { "ses_active" };
                let active = json!({"data":{(executing):{"type":"running"}}}).to_string();
                responses.push(("GET /api/session/active", active.clone()));
                if presence {
                    responses.push(("GET /api/info", server_info.to_string()));
                }
                responses.push((
                    "GET /api/session/ses_active",
                    json!({"data":session}).to_string(),
                ));
                if presence {
                    responses.push(("GET /api/session/active", active));
                }
                json!({"data":[{
                    "id":"per_pending","sessionID":"ses_active","action":"bash",
                    "resources":["echo hi"],"metadata":{"command":"echo hi"}
                }]})
            } else {
                responses.push(("GET /session/status", statuses.to_string()));
                responses.push(("GET /session/ses_active", session.to_string()));
                json!([{
                    "id":"per_pending","sessionID":"ses_active","permission":"bash",
                    "patterns":["echo hi"],"always":["echo *"],"metadata":{"command":"echo hi"}
                }])
            };
            if service {
                responses.push(("GET /api/permission/request", approval.to_string()));
                responses.push((
                    "POST /api/session/ses_active/permission/per_pending/reply",
                    String::new(),
                ));
            } else {
                responses.push(("GET /permission", approval.to_string()));
                responses.push(("POST /permission/per_pending/reply", "true".into()));
            }
            for (line, body) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new(&mut stream);
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                assert_eq!(request_line.trim_end(), format!("{line} HTTP/1.1"));
                let mut content_length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.is_empty() || header == "\r\n" {
                        break;
                    }
                    if let Some(length) =
                        header.to_ascii_lowercase().strip_prefix("content-length:")
                    {
                        content_length = length.trim().parse::<usize>().unwrap();
                    }
                }
                let mut request_body = vec![0; content_length];
                reader.read_exact(&mut request_body).unwrap();
                if line.starts_with("POST") {
                    assert_eq!(
                        serde_json::from_slice::<Value>(&request_body).unwrap(),
                        if service {
                            json!({"decision":"once"})
                        } else {
                            json!({"reply":"once"})
                        }
                    );
                }
                let status = if body.is_empty() {
                    "204 No Content"
                } else {
                    "200 OK"
                };
                let content_type = if body.starts_with('<') {
                    "text/html"
                } else {
                    "application/json"
                };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ).unwrap();
            }
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut server = OpenCode::new(&format!("http://{address}")).unwrap();
            server.presence_directory = directory.clone();
            let sessions = server.sessions().await.unwrap();
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].id, "ses_active");
            assert_eq!(sessions[0].status, if presence { "idle" } else { "busy" });
            assert_eq!(sessions[0].project.as_deref(), Some("project"));
            assert_eq!(
                sessions[0].model.as_deref(),
                service.then_some("claude-opus-4-7")
            );
            assert!(!sessions[0].can_compact);
            if let Some(path) = &directory {
                fs::remove_file(path.join("tui.json")).unwrap();
                assert!(server.sessions().await.unwrap().is_empty());
                fs::remove_dir(path).unwrap();
            }
            server
                .reply("ses_active", "per_pending", PermissionReply::Once)
                .await
                .unwrap();
        });
        fixture.join().unwrap();
    }
}
