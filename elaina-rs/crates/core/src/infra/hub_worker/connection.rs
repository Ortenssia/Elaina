//! One worker process behind the port: the turn state both protocols share,
//! text batching with credential redaction, tool and permission bookkeeping,
//! and ordered delivery to the observer. `pi_rpc` and `acp` hold what differs.
use super::{
    acp,
    paths::external_path,
    pi_rpc,
    process::{Frame, JsonProcess},
};
use crate::interface::hub_worker::*;
use crate::AppError;
use anyhow::{anyhow, bail, Result};
use futures::{future::BoxFuture, FutureExt};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    process::Command,
    sync::{oneshot, Mutex as AsyncMutex},
};

pub(super) const HANDSHAKE: Duration = Duration::from_secs(45);
/// Text is delivered once this much is pending, or every 100 ms.
const TEXT_BATCH_BYTES: usize = 4096;

#[derive(Clone)]
struct PendingPermission {
    id: WorkerRequestId,
    options: Vec<WorkerOption>,
}
struct Call {
    tool: String,
    input: String,
    finished: bool,
}
/// An ACP call announced before its input; it starts once the input is known.
pub(super) struct PendingCall {
    pub tool: String,
    pub input: Option<Value>,
}
pub(super) struct TurnState {
    pub id: String,
    calls: HashMap<String, Call>,
    pub pending_calls: HashMap<String, PendingCall>,
    permissions: HashMap<String, PendingPermission>,
    pending_text: String,
    /// The streamed text of the current Pi assistant message.
    pub message_text: String,
    pub stop_reason: Option<String>,
    pub settled: Option<oneshot::Sender<Result<WorkerTurnResult>>>,
}
impl TurnState {
    /// The input of a call that already started.
    pub fn started_input(&self, id: &str) -> Option<&str> {
        self.calls.get(id).map(|call| call.input.as_str())
    }
}
pub(super) struct State {
    pub identity: WorkerIdentity,
    pub turn: Option<TurnState>,
    pub cancelled: HashSet<String>,
    pub closed: bool,
}
impl State {
    pub fn turn_cancelled(&self) -> bool {
        self.turn
            .as_ref()
            .is_some_and(|turn| self.cancelled.contains(&turn.id))
    }
}

pub(super) struct WorkerConnection {
    pub protocol: WorkerProtocol,
    pub process: Arc<JsonProcess>,
    observer: WorkerObserver,
    pub state: Mutex<State>,
    admission: AsyncMutex<()>,
    timeout: u64,
    /// What the ACP agent advertised at `initialize`.
    pub acp: Mutex<acp::Capabilities>,
}

pub(super) fn app(error: anyhow::Error) -> AppError {
    AppError::Other(error.to_string())
}
pub(super) fn native_id(value: &Value) -> Result<WorkerRequestId> {
    if let Some(v) = value.as_str() {
        bounded_identifier(v)?;
        Ok(WorkerRequestId::String(v.into()))
    } else if let Some(v) = value.as_i64() {
        Ok(WorkerRequestId::Integer(v))
    } else {
        bail!("Native request identity must be a string or an integer")
    }
}
fn id_key(id: &WorkerRequestId) -> String {
    match id {
        WorkerRequestId::String(s) => format!("s:{s}"),
        WorkerRequestId::Integer(i) => format!("i:{i}"),
    }
}
pub(super) fn id_value(id: &WorkerRequestId) -> Value {
    match id {
        WorkerRequestId::String(s) => json!(s),
        WorkerRequestId::Integer(i) => json!(i),
    }
}
pub(super) fn bounded_identifier(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
        bail!("Invalid native identity");
    }
    Ok(())
}
/// The text of a string or an array of content blocks.
pub(super) fn text_content(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.into();
    }
    if let Some(content) = value.as_array() {
        return content
            .iter()
            .filter_map(|block| {
                block["text"]
                    .as_str()
                    .or_else(|| block["content"]["text"].as_str())
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    String::new()
}

fn command(launch: &WorkerLaunch) -> Command {
    let spec = &launch.command;
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(external_path(&spec.cwd))
        .env_clear()
        .envs(&spec.env);
    command
}

impl WorkerConnection {
    pub async fn open(launch: WorkerLaunch, observer: WorkerObserver) -> Result<Arc<Self>> {
        let (process, mut events) =
            JsonProcess::spawn(command(&launch), launch.secrets.clone()).await?;
        let this = Arc::new(Self {
            protocol: launch.protocol.clone(),
            process,
            observer,
            state: Mutex::new(State {
                identity: WorkerIdentity {
                    native_session_id: String::new(),
                    process_generation: crate::interface::new_protocol_id("worker_process"),
                    config_options: vec![],
                },
                turn: None,
                cancelled: HashSet::new(),
                closed: false,
            }),
            admission: AsyncMutex::new(()),
            timeout: launch.turn_timeout_seconds.max(1),
            acp: Mutex::new(acp::Capabilities::default()),
        });
        let weak = Arc::downgrade(&this);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                let frame = tokio::select! {
                    frame = events.recv() => frame,
                    _ = tick.tick() => {
                        let Some(this) = weak.upgrade() else { break };
                        if let Err(error) = this.flush_text().await {
                            this.fail(error).await;
                            break;
                        }
                        continue;
                    }
                };
                let Some(this) = weak.upgrade() else { break };
                let result = match frame {
                    Some(Frame::Event(value)) => this.event(value).await,
                    Some(Frame::Barrier(ack)) => {
                        let result = this.flush_text().await;
                        if result.is_ok() {
                            let _ = ack.send(());
                        }
                        result
                    }
                    Some(Frame::Closed(reason)) => Err(anyhow!("{reason}")),
                    None => Err(anyhow!("Worker event pipe ended")),
                };
                if let Err(error) = result {
                    this.fail(error).await;
                    break;
                }
            }
        });
        let setup = match &launch.protocol {
            WorkerProtocol::PiRpc { .. } => pi_rpc::configure(&this, &launch).await,
            WorkerProtocol::Acp { .. } => acp::configure(&this, &launch).await,
        };
        if let Err(error) = setup {
            this.process.terminate().await;
            return Err(anyhow!("{}", this.process.redact(&error.to_string())));
        }
        Ok(this)
    }

    pub fn is_pi(&self) -> bool {
        matches!(self.protocol, WorkerProtocol::PiRpc { .. })
    }

    pub async fn emit(&self, event: WorkerEvent) -> Result<()> {
        let turn_id = {
            let state = self.state.lock().unwrap();
            if state.closed || state.turn_cancelled() {
                return Ok(());
            }
            state.turn.as_ref().map(|turn| turn.id.clone())
        };
        let result = (self.observer)(WorkerUpdate { turn_id, event }).await;
        if result.is_err() {
            let state = self.state.lock().unwrap();
            if state.closed || state.turn_cancelled() {
                return Ok(());
            }
        }
        result.map_err(|e| anyhow!("{}", self.process.redact(&e.to_string())))
    }

    pub async fn flush_text(&self) -> Result<()> {
        self.flush_text_batch(false).await
    }
    pub async fn flush_text_final(&self) -> Result<()> {
        self.flush_text_batch(true).await
    }
    async fn flush_text_batch(&self, final_batch: bool) -> Result<()> {
        let text = {
            let mut state = self.state.lock().unwrap();
            if state.closed || state.turn_cancelled() {
                if let Some(turn) = state.turn.as_mut() {
                    turn.pending_text.clear()
                }
                return Ok(());
            }
            match state.turn.as_mut() {
                Some(turn) => {
                    let (visible, tail) =
                        self.process.redact_batch(&turn.pending_text, final_batch);
                    turn.pending_text = tail;
                    visible
                }
                None => String::new(),
            }
        };
        if !text.is_empty() {
            self.emit(WorkerEvent::Text { delta: text }).await?
        }
        Ok(())
    }

    pub async fn delta(&self, text: &str) -> Result<()> {
        let flush = {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                return Ok(());
            };
            if self.is_pi() {
                if turn.message_text.len().saturating_add(text.len()) > MAX_WORKER_MESSAGE_BYTES {
                    bail!("A worker message exceeded 4 MiB; the process was stopped");
                }
                turn.message_text.push_str(text);
            }
            turn.pending_text.push_str(text);
            turn.pending_text.len() >= TEXT_BATCH_BYTES
        };
        if flush {
            self.flush_text().await?;
        }
        Ok(())
    }

    /// Announces a call once. A repeated announcement must match the first.
    pub async fn tool_start(&self, id: &str, tool: &str, input: &Value) -> Result<()> {
        bounded_identifier(id)?;
        bounded_identifier(tool)?;
        let input = match input.as_str() {
            Some(text) => text.to_owned(),
            None => serde_json::to_string(input)?,
        };
        if self.process.contains_secret(id)
            || self.process.contains_secret(tool)
            || self.process.contains_secret(&input)
        {
            bail!("A worker tool call contains the active credential; the process was stopped");
        }
        self.flush_text().await?;
        let new = {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                return Ok(());
            };
            if let Some(existing) = turn.calls.get(id) {
                if existing.tool != tool || existing.input != input {
                    bail!("A worker reused a tool call identity with different input");
                }
                false
            } else {
                if turn.calls.len() + turn.pending_calls.len() >= MAX_WORKER_CALLS_PER_TURN {
                    bail!("A worker turn exceeded its tool call bound");
                }
                turn.calls.insert(
                    id.into(),
                    Call {
                        tool: tool.into(),
                        input: input.clone(),
                        finished: false,
                    },
                );
                true
            }
        };
        if new {
            self.emit(WorkerEvent::ToolStart {
                call_id: id.into(),
                tool: tool.into(),
                input,
            })
            .await?;
        }
        Ok(())
    }

    pub async fn tool_end(&self, id: &str, outcome: WorkerToolOutcome, output: &str) -> Result<()> {
        self.flush_text().await?;
        let output = self.process.redact(output);
        let new = {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                return Ok(());
            };
            let call = turn
                .calls
                .get_mut(id)
                .ok_or_else(|| anyhow!("A worker ended a tool call it never started"))?;
            let new = !call.finished;
            call.finished = true;
            new
        };
        if new {
            self.emit(WorkerEvent::ToolEnd {
                call_id: id.into(),
                outcome,
                output,
            })
            .await?;
        }
        Ok(())
    }

    pub async fn permission(
        &self,
        id: WorkerRequestId,
        call_id: &str,
        description: &str,
        options: Vec<WorkerOption>,
    ) -> Result<()> {
        self.flush_text().await?;
        let key = id_key(&id);
        if self.process.contains_secret(&key) {
            bail!("A worker permission identity contains the active credential")
        }
        {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                bail!("A worker asked for permission outside a turn")
            };
            if !turn.calls.contains_key(call_id)
                || turn.permissions.len() >= MAX_WORKER_PENDING_PERMISSIONS
                || turn.permissions.contains_key(&key)
            {
                bail!("A worker permission request is unbound or duplicated");
            }
            turn.permissions.insert(
                key,
                PendingPermission {
                    id: id.clone(),
                    options: options.clone(),
                },
            );
        }
        self.emit(WorkerEvent::PermissionRequest {
            request_id: id,
            call_id: call_id.into(),
            description: self.process.redact(description),
            options,
        })
        .await
    }

    async fn event(&self, value: Value) -> Result<()> {
        if self.state.lock().unwrap().turn_cancelled() {
            let handled = if self.is_pi() {
                pi_rpc::cancelled_event(self, &value).await?
            } else {
                acp::cancelled_event(self, &value).await?
            };
            if handled {
                return Ok(());
            }
        }
        if self.is_pi() {
            pi_rpc::event(self, value).await
        } else {
            acp::event(self, value).await
        }
    }

    async fn fail(&self, error: anyhow::Error) {
        let text = self.process.redact(&error.to_string());
        let unexpected = {
            let mut state = self.state.lock().unwrap();
            let unexpected = !state.closed;
            state.closed = true;
            if let Some(done) = state.turn.as_mut().and_then(|turn| turn.settled.take()) {
                let _ = done.send(Err(anyhow!("{text}")));
            }
            unexpected
        };
        let code = if text.contains("stdout closed") || text.contains("event pipe ended") {
            self.process.unexpected_exit_status().await
        } else {
            self.process.terminate().await;
            None
        };
        if unexpected {
            let turn_id = self
                .state
                .lock()
                .unwrap()
                .turn
                .as_ref()
                .map(|turn| turn.id.clone());
            let _ = (self.observer)(WorkerUpdate {
                turn_id,
                event: WorkerEvent::Exit {
                    code,
                    message: format!("The worker process exited unexpectedly ({code:?}): {text}"),
                },
            })
            .await;
        }
    }

    async fn run_turn(&self, turn_id: &str, text: &str) -> crate::Result<WorkerTurnResult> {
        let admission = self.admission.lock().await;
        let (done, settled) = oneshot::channel();
        {
            let mut state = self.state.lock().unwrap();
            if state.closed {
                return Err(AppError::Other("The worker process is closed".into()));
            }
            if state.cancelled.contains(turn_id) {
                return Ok(WorkerTurnResult {
                    outcome: WorkerTurnOutcome::Cancelled,
                    stop_reason: Some("cancelled_before_admission".into()),
                    error: None,
                });
            }
            if state.turn.is_some() {
                return Err(AppError::Other(
                    "The worker already has an active turn".into(),
                ));
            }
            state.turn = Some(TurnState {
                id: turn_id.into(),
                calls: HashMap::new(),
                pending_calls: HashMap::new(),
                permissions: HashMap::new(),
                pending_text: String::new(),
                message_text: String::new(),
                stop_reason: None,
                settled: Some(done),
            });
        }
        let request = if self.is_pi() {
            pi_rpc::prompt_request(text)
        } else {
            acp::prompt_request(&self.identity().native_session_id, text)
        };
        let pending = match self.process.begin_request(request).await {
            Ok(pending) => pending,
            Err(error) => {
                self.state.lock().unwrap().turn = None;
                return Err(app(error));
            }
        };
        drop(admission);
        let execution = async {
            let response = pending.wait(Duration::from_secs(self.timeout)).await?;
            if self.is_pi() {
                pi_rpc::settle(self, &response, settled).await
            } else {
                acp::settle(self, turn_id, &response).await
            }
        };
        let result = match tokio::time::timeout(Duration::from_secs(self.timeout), execution).await
        {
            Ok(result) => result,
            Err(_) => Err(anyhow!(
                "The worker turn timed out; the process was stopped"
            )),
        };
        if let Err(error) = &result {
            self.fail(anyhow!("{error}")).await;
        }
        self.state.lock().unwrap().turn = None;
        result.map_err(app)
    }
}

impl WorkerSession for WorkerConnection {
    fn identity(&self) -> WorkerIdentity {
        self.state.lock().unwrap().identity.clone()
    }
    fn prompt<'a>(
        &'a self,
        turn_id: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, crate::Result<WorkerTurnResult>> {
        self.run_turn(turn_id, text).boxed()
    }
    fn cancel_turn<'a>(&'a self, turn_id: &'a str) -> BoxFuture<'a, crate::Result<()>> {
        // Fence late callbacks and admission as soon as the port is called,
        // before waiting for the pipe or the admission lock.
        let fenced = {
            let mut state = self.state.lock().unwrap();
            if state.cancelled.len() >= MAX_WORKER_CANCELLED_TURNS
                && !state.cancelled.contains(turn_id)
            {
                false
            } else {
                state.cancelled.insert(turn_id.into());
                true
            }
        };
        async move {
            if !fenced {
                return Err(AppError::Other("The cancelled turn fence is full".into()));
            }
            let _admission = self.admission.lock().await;
            let active = self
                .state
                .lock()
                .unwrap()
                .turn
                .as_ref()
                .is_some_and(|turn| turn.id == turn_id);
            if !active {
                return Ok(());
            }
            if self.is_pi() {
                pi_rpc::cancel(self).await
            } else {
                acp::cancel(self).await
            }
            .map_err(app)
        }
        .boxed()
    }
    fn answer_permission<'a>(
        &'a self,
        request_id: &'a WorkerRequestId,
        option_id: &'a str,
    ) -> BoxFuture<'a, crate::Result<()>> {
        async move {
            let _admission = self.admission.lock().await;
            {
                let mut state = self.state.lock().unwrap();
                if state.closed {
                    return Err(AppError::Other("The worker process is closed".into()));
                }
                if state.turn_cancelled() {
                    return Err(AppError::Other(
                        "The permission belongs to a cancelled turn".into(),
                    ));
                }
                let turn = state
                    .turn
                    .as_mut()
                    .ok_or_else(|| AppError::Other("The permission has no active turn".into()))?;
                let key = id_key(request_id);
                let permission = turn.permissions.get(&key).ok_or_else(|| {
                    AppError::Other("The permission is stale or already answered".into())
                })?;
                if &permission.id != request_id
                    || !permission
                        .options
                        .iter()
                        .any(|option| option.id == option_id)
                {
                    return Err(AppError::Other(
                        "The option is not one this request offered".into(),
                    ));
                }
                turn.permissions.remove(&key);
            }
            let reply = if self.is_pi() {
                pi_rpc::answer(request_id, option_id)
            } else {
                acp::answer(request_id, option_id)
            };
            self.process.write(reply).await.map_err(app)
        }
        .boxed()
    }
    fn close<'a>(&'a self) -> BoxFuture<'a, crate::Result<()>> {
        async move {
            let _admission = self.admission.lock().await;
            {
                let mut state = self.state.lock().unwrap();
                state.closed = true;
                if let Some(id) = state.turn.as_ref().map(|turn| turn.id.clone()) {
                    state.cancelled.insert(id);
                }
            }
            if !self.is_pi() {
                acp::close_session(self).await;
            }
            self.process.close().await.map_err(app)
        }
        .boxed()
    }
}
