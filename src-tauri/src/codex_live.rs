use futures_util::{
    stream::{SplitSink, SplitStream},
    SinkExt, StreamExt,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, Mutex as AsyncMutex};
use tokio::task::JoinHandle;
use tokio_tungstenite::{tungstenite::Message, WebSocketStream};

#[cfg(unix)]
type LocalSocket = tokio::net::UnixStream;
#[cfg(not(unix))]
type LocalSocket = tokio::io::DuplexStream;
type Socket = WebSocketStream<LocalSocket>;

const RPC_TIMEOUT: Duration = Duration::from_secs(4);
#[cfg(unix)]
const MAX_FRAME: usize = 2 * 1024 * 1024;
const MAX_APPROVALS: usize = 50;
static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLiveSnapshot {
    pub connected: bool,
    pub connection_id: Option<String>,
    pub sessions: Vec<CodexLiveSession>,
    pub approvals: Vec<CodexLiveApproval>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CompactStatus {
    Requested,
    Completed,
    Failed,
    Unconfirmed,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLiveSession {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub project: Option<String>,
    pub model: Option<String>,
    pub status: &'static str,
    pub can_compact: bool,
    pub context_percent: Option<f64>,
    pub compact_status: Option<CompactStatus>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLiveApproval {
    pub id: String,
    pub thread_id: String,
    pub kind: &'static str,
    pub command: Option<String>,
    pub reason: Option<String>,
    pub cwd: Option<String>,
}

struct PendingApproval {
    raw_id: Value,
    view: CodexLiveApproval,
    answered: bool,
}

type RpcSender = oneshot::Sender<Result<Value, String>>;

struct Session {
    snapshot: CodexLiveSnapshot,
    pending: HashMap<u64, RpcSender>,
    approvals: Vec<PendingApproval>,
    next_approval: u64,
    threads: HashMap<String, ThreadState>,
}

#[derive(Default)]
struct ThreadState {
    subscribed: bool,
    context_percent: Option<f64>,
    compact_status: Option<CompactStatus>,
    compact_started_at: Option<Instant>,
    compaction_turn: Option<String>,
}

impl Session {
    fn new() -> Self {
        Self {
            snapshot: CodexLiveSnapshot {
                connection_id: Some(NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed).to_string()),
                ..CodexLiveSnapshot::default()
            },
            pending: HashMap::new(),
            approvals: Vec::new(),
            next_approval: 0,
            threads: HashMap::new(),
        }
    }

    fn receive(&mut self, frame: Value) {
        if let Some(method) = frame["method"].as_str() {
            let params = &frame["params"];
            let Some(thread) = params["threadId"].as_str() else {
                return;
            };
            let Some(state) = self
                .threads
                .get_mut(thread)
                .filter(|state| state.subscribed)
            else {
                return;
            };
            match method {
                "serverRequest/resolved" => self.approvals.retain(|request| {
                    request.view.thread_id != thread || request.raw_id != params["requestId"]
                }),
                "thread/tokenUsage/updated" => {
                    let usage = &params["tokenUsage"];
                    state.context_percent = usage["last"]["totalTokens"]
                        .as_u64()
                        .zip(
                            usage["modelContextWindow"]
                                .as_u64()
                                .filter(|&count| count > 0),
                        )
                        .map(|(used, capacity)| (100.0 * used as f64 / capacity as f64).min(100.0));
                }
                "item/completed" if params["item"]["type"] == "contextCompaction" => {
                    state.context_percent = None;
                    if state.compact_status == Some(CompactStatus::Requested) {
                        state.compaction_turn = params["turnId"].as_str().map(str::to_owned);
                    }
                }
                "turn/completed"
                    if state.compact_status == Some(CompactStatus::Requested)
                        && state.compaction_turn.is_some()
                        && state.compaction_turn.as_deref() == params["turn"]["id"].as_str() =>
                {
                    state.compact_status = Some(if params["turn"]["status"] == "completed" {
                        CompactStatus::Completed
                    } else {
                        CompactStatus::Failed
                    });
                }
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    let raw_id = &frame["id"];
                    if (!raw_id.is_i64() && !raw_id.is_string())
                        || self
                            .approvals
                            .iter()
                            .any(|request| &request.raw_id == raw_id)
                        || self.approvals.len() >= MAX_APPROVALS
                    {
                        return;
                    }
                    let is_command = method == "item/commandExecution/requestApproval";
                    let command = params["command"].as_str().map(str::to_owned);
                    let cwd = params[if is_command { "cwd" } else { "grantRoot" }]
                        .as_str()
                        .map(str::to_owned);
                    let reason = params["reason"].as_str().map(str::to_owned);
                    // An approval needs an identifiable action in the UI.
                    if is_command && command.is_none() || !is_command && cwd.is_none() {
                        return;
                    }
                    self.next_approval += 1;
                    let connection = self.snapshot.connection_id.as_deref().unwrap_or_default();
                    self.approvals.push(PendingApproval {
                        raw_id: raw_id.clone(),
                        view: CodexLiveApproval {
                            id: format!("{connection}:{}", self.next_approval),
                            thread_id: thread.to_owned(),
                            kind: if is_command { "command" } else { "fileChange" },
                            command,
                            reason,
                            cwd,
                        },
                        answered: false,
                    });
                }
                _ => {}
            }
        } else if let Some(id) = frame["id"].as_u64() {
            if let Some(sender) = self.pending.remove(&id) {
                let reply = frame
                    .get("result")
                    .cloned()
                    .ok_or_else(|| "Codex App Server rejected the request.".to_owned());
                let _ = sender.send(reply);
            }
        }
    }
}

struct Connection {
    input: SplitSink<Socket, Message>,
    receiver: JoinHandle<()>,
    session: Arc<Mutex<Session>>,
    next_request: u64,
    refreshed_at: Option<Instant>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.receiver.abort();
    }
}

impl Connection {
    async fn send(&mut self, value: Value) -> Result<(), String> {
        let message = Message::Text(value.to_string().into());
        tokio::time::timeout(RPC_TIMEOUT, self.input.send(message))
            .await
            .map_err(|_| "The Codex connection timed out.".to_owned())?
            .map_err(|_| "The Codex connection closed.".to_owned())
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_request += 1;
        let id = self.next_request;
        let (sender, receiver) = oneshot::channel();
        self.session.lock().unwrap().pending.insert(id, sender);
        let result = match self
            .send(json!({"id":id,"method":method,"params":params}))
            .await
        {
            Ok(()) => match tokio::time::timeout(RPC_TIMEOUT, receiver).await {
                Ok(Ok(result)) => result,
                _ => Err("No response from Codex App Server.".to_owned()),
            },
            Err(error) => Err(error),
        };
        self.session.lock().unwrap().pending.remove(&id);
        result
    }

    async fn refresh(&mut self) -> Result<(), String> {
        if self
            .refreshed_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(3))
        {
            return Ok(());
        }
        let loaded = self
            .call("thread/loaded/list", json!({"limit":100}))
            .await?;
        let loaded_ids = loaded["data"]
            .as_array()
            .ok_or_else(|| "Could not read the Codex session list.".to_owned())?;
        let list = if loaded_ids.is_empty() {
            json!({"data":[]})
        } else {
            self.call(
                "thread/list",
                json!({"limit":100,"archived":false,"includedThreadIds":loaded_ids,"currentAccountOnly":true}),
            )
            .await?
        };
        let sessions = loaded_sessions(&list, loaded_ids);
        let (subscribe, unsubscribe) = {
            let mut session = self.session.lock().unwrap();
            for thread in &sessions {
                session.threads.entry(thread.id.clone()).or_default();
            }
            let mut subscribe = Vec::new();
            let mut unsubscribe = Vec::new();
            let Session { threads, approvals, .. } = &mut *session;
            for (id, state) in threads {
                let thread = sessions.iter().find(|thread| &thread.id == id);
                if state.compact_status == Some(CompactStatus::Requested)
                    && state
                        .compact_started_at
                        .is_some_and(|at| at.elapsed() > Duration::from_secs(120))
                {
                    state.compact_status = Some(CompactStatus::Unconfirmed);
                }
                if thread.is_some_and(|thread| thread.status == "active") && !state.subscribed {
                    subscribe.push(id.clone());
                } else if state.subscribed
                    && (thread.is_none()
                        || thread.is_some_and(|thread| thread.status == "idle")
                            && state.compact_status != Some(CompactStatus::Requested)
                            && !approvals.iter().any(|approval| &approval.view.thread_id == id))
                {
                    unsubscribe.push(id.clone());
                }
            }
            session.snapshot.sessions = sessions;
            session.snapshot.error = (!loaded["nextCursor"].is_null()
                || !list["nextCursor"].is_null())
            .then(|| "Only the first 100 loaded Codex sessions were checked.".to_owned());
            (subscribe, unsubscribe)
        };
        for id in unsubscribe {
            if self
                .call("thread/unsubscribe", json!({"threadId":id}))
                .await
                .is_ok()
            {
                self.clear_subscription(&id);
            }
        }
        {
            let mut session = self.session.lock().unwrap();
            let listed: std::collections::HashSet<_> = session
                .snapshot
                .sessions
                .iter()
                .map(|thread| thread.id.clone())
                .collect();
            session
                .threads
                .retain(|id, state| state.subscribed || listed.contains(id));
        }
        for id in subscribe {
            // An active turn may replay its pending approval before resume returns.
            let _ = self.subscribe(&id).await;
        }
        self.refreshed_at = Some(Instant::now());
        Ok(())
    }

    async fn subscribe(&mut self, id: &str) -> Result<(), String> {
        {
            let mut session = self.session.lock().unwrap();
            let state = session
                .threads
                .get_mut(id)
                .ok_or("The Codex session is no longer open.")?;
            if state.subscribed {
                return Ok(());
            }
            state.subscribed = true;
        }
        if let Err(error) = self
            .call("thread/resume", json!({"threadId":id,"excludeTurns":true}))
            .await
        {
            self.clear_subscription(id);
            return Err(error);
        }
        Ok(())
    }

    fn clear_subscription(&self, id: &str) {
        let mut session = self.session.lock().unwrap();
        if let Some(state) = session.threads.get_mut(id) {
            state.subscribed = false;
        }
        session
            .approvals
            .retain(|request| request.view.thread_id != id);
    }
}

fn loaded_sessions(response: &Value, loaded_ids: &[Value]) -> Vec<CodexLiveSession> {
    response["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|thread| {
            let id = thread["id"].as_str()?;
            if !thread["parentThreadId"].is_null() || thread["source"].get("subagent").is_some() {
                return None;
            }
            let status = match thread["status"]["type"].as_str() {
                Some("active") => "active",
                Some("idle") => "idle",
                _ => return None,
            };
            if !loaded_ids.iter().any(|loaded| loaded.as_str() == Some(id)) {
                return None;
            }
            let title = thread["name"]
                .as_str()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or("Codex session")
                .to_owned();
            let project = thread["cwd"]
                .as_str()
                .and_then(|cwd| std::path::Path::new(cwd).file_name())
                .and_then(|name| name.to_str())
                .map(str::to_owned);
            Some(CodexLiveSession {
                id: id.to_owned(),
                title,
                project,
                model: thread["model"]
                    .as_str()
                    .filter(|model| !model.is_empty())
                    .map(str::to_owned),
                status,
                can_compact: false,
                context_percent: None,
                compact_status: None,
                updated_at: thread["updatedAt"].as_i64().unwrap_or_default(),
            })
        })
        .collect()
}

async fn read_frames(mut input: SplitStream<Socket>, session: Arc<Mutex<Session>>) {
    while let Some(Ok(frame)) = input.next().await {
        match frame {
            Message::Text(text) => {
                let Ok(message) = serde_json::from_str(text.as_str()) else {
                    break;
                };
                session.lock().unwrap().receive(message);
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    let mut session = session.lock().unwrap();
    session.snapshot = CodexLiveSnapshot {
        error: Some("The Codex App Server connection closed.".to_owned()),
        ..CodexLiveSnapshot::default()
    };
    session.pending.clear();
    session.approvals.clear();
    session.threads.clear();
}

#[derive(Default)]
pub struct CodexLive {
    operation: AsyncMutex<Option<Connection>>,
    published: Mutex<Option<Arc<Mutex<Session>>>>,
}

#[cfg(unix)]
fn socket_path(path: Option<String>) -> Result<PathBuf, String> {
    use std::os::unix::fs::FileTypeExt;

    let path = if let Some(path) = path.filter(|path| !path.trim().is_empty()) {
        PathBuf::from(path)
    } else {
        std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
            .ok_or_else(|| "Codex directory not found.".to_owned())?
            .join("app-server-control/app-server-control.sock")
    };
    if !path.is_absolute()
        || !std::fs::metadata(&path).is_ok_and(|meta| meta.file_type().is_socket())
    {
        return Err("No running Codex App Server socket found.".to_owned());
    }
    Ok(path)
}

#[cfg(unix)]
async fn connect_socket(path: Option<String>) -> Result<Socket, String> {
    use tokio_tungstenite::{client_async_with_config, tungstenite::protocol::WebSocketConfig};

    let path = socket_path(path)?;
    let stream = tokio::time::timeout(RPC_TIMEOUT, LocalSocket::connect(path))
        .await
        .map_err(|_| "Connecting to the Codex socket timed out.".to_owned())?
        .map_err(|_| "Could not connect to the Codex App Server socket.".to_owned())?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    let (socket, _) = tokio::time::timeout(
        RPC_TIMEOUT,
        client_async_with_config("ws://localhost/", stream, Some(config)),
    )
    .await
    .map_err(|_| "The Codex WebSocket connection timed out.".to_owned())?
    .map_err(|_| "Could not open the Codex WebSocket connection.".to_owned())?;
    Ok(socket)
}

#[cfg(not(unix))]
async fn connect_socket(_: Option<String>) -> Result<Socket, String> {
    Err("The local Codex socket is not verified on this platform.".to_owned())
}

impl CodexLive {
    pub async fn connect(&self, socket_path_override: Option<String>) -> Result<(), String> {
        let mut operation = self.operation.lock().await;
        *operation = None;
        *self.published.lock().unwrap() = None;
        let (input, output) = connect_socket(socket_path_override).await?.split();
        let session = Arc::new(Mutex::new(Session::new()));
        let receiver = tokio::spawn(read_frames(output, session.clone()));
        let mut connection = Connection {
            input,
            receiver,
            session: session.clone(),
            next_request: 0,
            refreshed_at: None,
        };
        connection
            .call(
                "initialize",
                json!({"clientInfo":{"name":"docket","version":env!("CARGO_PKG_VERSION")},
                    "capabilities":{"experimentalApi":true,"requiredHumanApproval":true}}),
            )
            .await?;
        connection.send(json!({"method":"initialized"})).await?;
        connection.refresh().await?;
        {
            let mut live = session.lock().unwrap();
            if live.snapshot.connection_id.is_none() {
                return Err(disconnected());
            }
            live.snapshot.connected = true;
        }
        *self.published.lock().unwrap() = Some(session);
        *operation = Some(connection);
        Ok(())
    }

    pub fn snapshot(&self) -> CodexLiveSnapshot {
        let published = self.published.lock().unwrap();
        let Some(session) = published.as_ref() else {
            return CodexLiveSnapshot::default();
        };
        let session = session.lock().unwrap();
        let mut snapshot = session.snapshot.clone();
        snapshot.approvals = session
            .approvals
            .iter()
            .filter(|request| !request.answered)
            .map(|request| request.view.clone())
            .collect();
        for thread in &mut snapshot.sessions {
            if let Some(state) = session.threads.get(&thread.id) {
                thread.context_percent = state.context_percent;
                thread.compact_status = state.compact_status;
                thread.can_compact = snapshot.connected
                    && thread.status == "idle"
                    && state.compact_status != Some(CompactStatus::Requested)
                    && !session
                        .approvals
                        .iter()
                        .any(|request| request.view.thread_id == thread.id);
            }
        }
        snapshot
    }

    pub async fn refresh(&self) {
        if let Ok(mut operation) = self.operation.try_lock() {
            if let Some(connection) = operation.as_mut() {
                if let Err(error) = connection.refresh().await {
                    let mut session = connection.session.lock().unwrap();
                    session.snapshot.sessions.clear();
                    session.snapshot.error = Some(error);
                }
            }
        }
    }

    pub async fn reply(&self, approval_id: &str, accept: bool) -> Result<(), String> {
        let mut operation = self.operation.lock().await;
        let connection = operation.as_mut().ok_or_else(disconnected)?;
        let id = {
            let session = connection.session.lock().unwrap();
            if !session.snapshot.connected {
                return Err(disconnected());
            }
            session
                .approvals
                .iter()
                .find(|request| !request.answered && request.view.id == approval_id)
                .map(|request| request.raw_id.clone())
                .ok_or_else(|| "This Codex request is no longer pending.".to_owned())?
        };
        let decision = if accept { "accept" } else { "decline" };
        connection
            .send(json!({"id":id,"result":{"decision":decision}}))
            .await?;
        let mut session = connection.session.lock().unwrap();
        if let Some(request) = session
            .approvals
            .iter_mut()
            .find(|request| request.view.id == approval_id)
        {
            request.answered = true;
        }
        Ok(())
    }

    pub async fn compact(&self, thread_id: &str, connection_id: &str) -> Result<(), String> {
        let mut operation = self.operation.lock().await;
        let connection = operation.as_mut().ok_or_else(disconnected)?;
        {
            let session = connection.session.lock().unwrap();
            validate_generation(&session, connection_id)?;
            if !session
                .snapshot
                .sessions
                .iter()
                .any(|thread| thread.id == thread_id)
            {
                return Err("The Codex session is no longer open.".into());
            }
        }
        connection.subscribe(thread_id).await?;
        let current = connection
            .call(
                "thread/read",
                json!({"threadId":thread_id,"includeTurns":false}),
            )
            .await?;
        if current["thread"]["status"]["type"] != "idle" {
            return Err("The Codex session must be idle to compact.".to_owned());
        }
        {
            let mut session = connection.session.lock().unwrap();
            validate_generation(&session, connection_id)?;
            if session
                .approvals
                .iter()
                .any(|request| request.view.thread_id == thread_id)
            {
                return Err("This session has a pending decision.".to_owned());
            }
            let state = session
                .threads
                .get_mut(thread_id)
                .ok_or_else(disconnected)?;
            if state.compact_status == Some(CompactStatus::Requested) {
                return Err("A compact is already running in this session.".into());
            }
            state.compact_status = Some(CompactStatus::Requested);
            state.compact_started_at = Some(Instant::now());
            state.compaction_turn = None;
        }
        if let Err(error) = connection
            .call("thread/compact/start", json!({"threadId":thread_id}))
            .await
        {
            let mut session = connection.session.lock().unwrap();
            if let Some(state) = session.threads.get_mut(thread_id) {
                if state.compact_status == Some(CompactStatus::Requested) {
                    state.compact_status = Some(CompactStatus::Unconfirmed);
                }
            }
            return Err(error);
        }
        Ok(())
    }

    pub async fn disconnect(&self) {
        let mut operation = self.operation.lock().await;
        *self.published.lock().unwrap() = None;
        *operation = None;
    }
}

fn disconnected() -> String {
    "Not connected to Codex App Server.".to_owned()
}

fn validate_generation(session: &Session, connection_id: &str) -> Result<(), String> {
    if session.snapshot.connected
        && session.snapshot.connection_id.as_deref() == Some(connection_id)
    {
        Ok(())
    } else {
        Err(disconnected())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn socket_path_accepts_a_link_to_a_socket() {
        use std::os::unix::{fs::symlink, net::UnixListener};

        let dir = std::env::temp_dir().join(format!("docket-sock-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let socket = dir.join("s");
        let alias = dir.join("a");
        let listener = UnixListener::bind(&socket).unwrap();
        symlink(&socket, &alias).unwrap();
        let result = socket_path(Some(alias.to_string_lossy().into_owned()));
        drop(listener);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(result, Ok(alias));
    }

    #[test]
    fn loaded_root_threads_stay_visible_when_idle() {
        let response = json!({"data":[
            {"id":"running","name":"Worker","status":{"type":"active","activeFlags":[]}},
            {"id":"history","status":{"type":"notLoaded"}},
            {"id":"idle","model":"gpt-6.2-sol","status":{"type":"idle"}},
            {"id":"closed","status":{"type":"idle"}},
            {"id":"child","parentThreadId":"idle","status":{"type":"active"}}
        ]});
        let loaded = ["running", "idle", "child"].map(|id| json!(id));
        let sessions = loaded_sessions(&response, &loaded);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, "running");
        assert_eq!(sessions[1].id, "idle");
        assert_eq!(sessions[1].status, "idle");
        assert_eq!(sessions[1].model.as_deref(), Some("gpt-6.2-sol"));
    }

    #[test]
    fn context_usage_tracks_last_request_of_attached_thread() {
        let mut session = Session::new();
        session
            .threads
            .entry("attached".into())
            .or_default()
            .subscribed = true;
        let update = |thread, capacity: Value| {
            json!({
                "method": "thread/tokenUsage/updated",
                "params": {"threadId": thread, "tokenUsage": {
                    "last": {"totalTokens": 50}, "total": {"totalTokens": 1000},
                    "modelContextWindow": capacity
                }}
            })
        };
        session.receive(update("other", json!(100)));
        assert_eq!(session.threads["attached"].context_percent, None);
        session.receive(update("attached", json!(100)));
        assert_eq!(session.threads["attached"].context_percent, Some(50.0));
        session.receive(json!({"method":"item/completed","params":{
            "threadId":"attached","item":{"type":"contextCompaction"}
        }}));
        assert_eq!(session.threads["attached"].context_percent, None);
        session.receive(update("attached", json!(0)));
        assert_eq!(session.threads["attached"].context_percent, None);
    }

    #[test]
    fn compaction_needs_a_matching_completed_turn() {
        let mut session = Session::new();
        session
            .threads
            .entry("thread".into())
            .or_default()
            .subscribed = true;
        session.threads.get_mut("thread").unwrap().compact_status = Some(CompactStatus::Requested);
        session.receive(json!({"method":"item/completed","params":{
            "threadId":"thread","turnId":"compact","item":{"type":"contextCompaction"}
        }}));
        session.receive(json!({"method":"turn/completed","params":{
            "threadId":"thread","turn":{"id":"another","status":"completed"}
        }}));
        assert_eq!(
            session.threads["thread"].compact_status,
            Some(CompactStatus::Requested)
        );
        session.receive(json!({"method":"turn/completed","params":{
            "threadId":"thread","turn":{"id":"compact","status":"completed"}
        }}));
        assert_eq!(
            session.threads["thread"].compact_status,
            Some(CompactStatus::Completed)
        );
    }

    #[cfg(unix)]
    #[test]
    fn automatically_subscribes_and_replies_to_two_active_threads() {
        use tokio::net::UnixListener;
        use tokio_tungstenite::accept_async;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let dir = std::env::temp_dir().join(format!("docket-multi-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("server.sock");
            let listener = UnixListener::bind(&path).unwrap();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut socket = accept_async(stream).await.unwrap();
                let mut decisions = HashMap::new();
                while decisions.len() < 2 {
                    let frame = socket.next().await.unwrap().unwrap();
                    let request: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
                    let result = match request["method"].as_str() {
                        Some("initialize") => json!({}),
                        Some("initialized") => continue,
                        Some("thread/loaded/list") => json!({"data":["one","two","idle"]}),
                        Some("thread/list") => json!({"data":[
                            {"id":"one","status":{"type":"active"}},
                            {"id":"two","status":{"type":"active"}},
                            {"id":"idle","status":{"type":"idle"}}
                        ]}),
                        Some("thread/resume") => {
                            let thread = request["params"]["threadId"].as_str().unwrap();
                            assert!(matches!(thread, "one" | "two"));
                            let approval = json!({"method":"item/commandExecution/requestApproval",
                                "id":format!("approval-{thread}"),
                                "params":{"threadId":thread,"command":"echo test"}});
                            socket
                                .send(Message::Text(approval.to_string().into()))
                                .await
                                .unwrap();
                            json!({"thread":{"id":thread,"status":{"type":"active"}}})
                        }
                        None => {
                            decisions.insert(
                                request["id"].as_str().unwrap().to_owned(),
                                request["result"]["decision"].as_str().unwrap().to_owned(),
                            );
                            continue;
                        }
                        other => panic!("unexpected method {other:?}"),
                    };
                    socket
                        .send(Message::Text(
                            json!({"id":request["id"],"result":result})
                                .to_string()
                                .into(),
                        ))
                        .await
                        .unwrap();
                }
                decisions
            });

            let live = CodexLive::default();
            live.connect(Some(path.to_string_lossy().into_owned()))
                .await
                .unwrap();
            let snapshot = live.snapshot();
            assert_eq!(snapshot.sessions.len(), 3);
            assert_eq!(snapshot.approvals.len(), 2);
            for approval in &snapshot.approvals {
                live.reply(&approval.id, approval.thread_id == "one")
                    .await
                    .unwrap();
            }
            let decisions = tokio::time::timeout(RPC_TIMEOUT, server)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(decisions["approval-one"], "accept");
            assert_eq!(decisions["approval-two"], "decline");
            live.disconnect().await;
            std::fs::remove_dir_all(dir).unwrap();
        });
    }

    #[test]
    fn approvals_are_scoped_to_attached_thread_and_connection() {
        let request = json!({"method":"item/commandExecution/requestApproval","id":"request",
            "params":{"threadId":"the-thread","command":"echo test"}});
        let mut session = Session::new();
        session.receive(request.clone());
        assert!(session.approvals.is_empty());

        session
            .threads
            .entry("the-thread".into())
            .or_default()
            .subscribed = true;
        session.receive(request.clone());
        session.receive(request);
        assert_eq!(session.approvals.len(), 1);

        session
            .threads
            .entry("second-thread".into())
            .or_default()
            .subscribed = true;
        session.receive(
            json!({"method":"item/commandExecution/requestApproval","id":"second-request",
            "params":{"threadId":"second-thread","command":"echo another"}}),
        );
        assert_eq!(session.approvals.len(), 2);
        let id = session.approvals[0].view.id.clone();
        let mut another = Session::new();
        another
            .threads
            .entry("the-thread".into())
            .or_default()
            .subscribed = true;
        another.receive(
            json!({"method":"item/commandExecution/requestApproval","id":"request",
            "params":{"threadId":"the-thread","command":"echo test"}}),
        );
        assert_ne!(another.approvals[0].view.id, id);

        session.receive(json!({"method":"serverRequest/resolved","params":{"threadId":"the-thread","requestId":"request"}}));
        assert_eq!(session.approvals.len(), 1);
        assert_eq!(session.approvals[0].view.thread_id, "second-thread");
    }
}
