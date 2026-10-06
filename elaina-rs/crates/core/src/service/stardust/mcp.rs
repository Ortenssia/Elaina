//! MCP servers as a tool source: definitions in PostgreSQL, one live session
//! per enabled server, and its tools as dangerous, grant-gated capabilities
//! `capability.mcp.<server>.<tool>` that appear and disappear with it.
use crate::domain::stardust::mcp::{McpServer, McpServerDraft};
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::infra::mcp::{ListedTool, McpConnection};
use crate::interface::capability::{
    Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::registry::ObjectRegistry;
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// Time a server gets to start and answer the handshake, and to list tools.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How a server is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum McpHealth {
    Connecting,
    /// Connected, every listed tool usable.
    Supported,
    /// Connected, some tools skipped.
    Degraded,
    /// Could not start or connect, or the connection ended.
    Unsupported,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSkippedTool {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerStatus {
    pub health: McpHealth,
    /// The registered tools' capability ids.
    pub tools: Vec<String>,
    pub skipped: Vec<McpSkippedTool>,
    pub error: Option<String>,
}
impl McpServerStatus {
    fn of(health: McpHealth) -> Self {
        Self {
            health,
            tools: vec![],
            skipped: vec![],
            error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerView {
    #[serde(flatten)]
    pub server: McpServer,
    pub status: McpServerStatus,
}

/// Opens a session for a server definition; tests substitute in-process servers.
pub type McpConnector =
    Arc<dyn Fn(McpServer) -> BoxFuture<'static, Result<McpConnection>> + Send + Sync>;

struct Live {
    generation: u64,
    timeout: Duration,
    connection: Option<Arc<McpConnection>>,
    status: McpServerStatus,
}

pub struct McpService {
    store: Arc<PostgresWorkbenchRepository>,
    registry: Arc<ObjectRegistry>,
    connector: McpConnector,
    live: Mutex<HashMap<String, Live>>,
    generation: AtomicU64,
}

impl McpService {
    pub fn new(
        store: Arc<PostgresWorkbenchRepository>,
        registry: Arc<ObjectRegistry>,
        connector: Option<McpConnector>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            registry,
            connector: connector.unwrap_or_else(|| {
                Arc::new(|server: McpServer| {
                    Box::pin(async move {
                        McpConnection::connect(&server.transport, CONNECT_TIMEOUT).await
                    })
                })
            }),
            live: Mutex::new(HashMap::new()),
            generation: AtomicU64::new(0),
        })
    }

    /// Connects every enabled server in the background.
    pub fn start(self: &Arc<Self>) -> Result<()> {
        for server in self.store.mcp_servers()? {
            self.launch(server);
        }
        Ok(())
    }

    pub fn servers(&self) -> Result<Vec<McpServerView>> {
        let live = self.live.lock().map_err(lock_error)?;
        Ok(self
            .store
            .mcp_servers()?
            .into_iter()
            .map(|server| {
                let status = live.get(&server.id).map_or_else(
                    || {
                        McpServerStatus::of(if server.enabled {
                            McpHealth::Connecting
                        } else {
                            McpHealth::Disabled
                        })
                    },
                    |entry| entry.status.clone(),
                );
                McpServerView { server, status }
            })
            .collect())
    }

    pub fn create(self: &Arc<Self>, id: &str, draft: &McpServerDraft) -> Result<McpServerView> {
        let server = self.store.create_mcp_server(id, draft)?;
        self.launch(server.clone());
        self.view(server)
    }

    pub fn save(
        self: &Arc<Self>,
        id: &str,
        expected_revision: u64,
        draft: &McpServerDraft,
    ) -> Result<McpServerView> {
        let server = self.store.save_mcp_server(id, expected_revision, draft)?;
        self.launch(server.clone());
        self.view(server)
    }

    pub fn delete(&self, id: &str, expected_revision: u64) -> Result<()> {
        self.store.delete_mcp_server(id, expected_revision)?;
        let removed = self.live.lock().map_err(lock_error)?.remove(id);
        if let Some(entry) = removed {
            self.withdraw(&entry.status.tools);
            close_later(entry.connection);
        }
        Ok(())
    }

    /// Reconnects a server and lists its tools again.
    pub fn refresh(self: &Arc<Self>, id: &str) -> Result<McpServerView> {
        let server = self.store.mcp_server(id)?;
        self.launch(server.clone());
        self.view(server)
    }

    /// Calls a tool of a connected server.
    pub async fn call(&self, server: &str, tool: &str, arguments: serde_json::Value) -> Result<serde_json::Value> {
        let (connection, timeout, generation) = {
            let live = self.live.lock().map_err(lock_error)?;
            let entry = live.get(server).ok_or_else(|| not_connected(server))?;
            (
                entry.connection.clone().ok_or_else(|| not_connected(server))?,
                entry.timeout,
                entry.generation,
            )
        };
        let result = connection.call(tool, arguments, timeout).await;
        if result.is_err() && connection.is_closed() {
            self.lost(server, generation, &connection);
        }
        result
    }

    fn view(&self, server: McpServer) -> Result<McpServerView> {
        let status = self
            .live
            .lock()
            .map_err(lock_error)?
            .get(&server.id)
            .map(|entry| entry.status.clone())
            .unwrap_or_else(|| McpServerStatus::of(McpHealth::Disabled));
        Ok(McpServerView { server, status })
    }

    /// Replaces a server's session: the old one ends and its tools leave;
    /// an enabled server connects again in the background.
    fn launch(self: &Arc<Self>, server: McpServer) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let health = if server.enabled {
            McpHealth::Connecting
        } else {
            McpHealth::Disabled
        };
        let previous = self.live.lock().ok().and_then(|mut live| {
            live.insert(
                server.id.clone(),
                Live {
                    generation,
                    timeout: Duration::from_secs(server.timeout_seconds.into()),
                    connection: None,
                    status: McpServerStatus::of(health),
                },
            )
        });
        if let Some(previous) = previous {
            self.withdraw(&previous.status.tools);
            close_later(previous.connection);
        }
        if server.enabled {
            let service = self.clone();
            tokio::spawn(async move { service.establish(server, generation).await });
        }
    }

    async fn establish(self: Arc<Self>, server: McpServer, generation: u64) {
        let opened = async {
            let connection = (self.connector)(server.clone()).await?;
            match connection.list_tools(CONNECT_TIMEOUT).await {
                Ok(listed) => Ok((connection, listed)),
                Err(error) => {
                    let error = match connection.stderr_tail() {
                        Some(tail) => AppError::Api(format!("{error}\n服务器输出：{tail}")),
                        None => error,
                    };
                    connection.close().await;
                    Err(error)
                }
            }
        }
        .await;
        let to_close = {
            let Ok(mut live) = self.live.lock() else { return };
            let current = live
                .get(&server.id)
                .is_some_and(|entry| entry.generation == generation);
            match opened {
                Ok((connection, listed)) if current => {
                    let (capabilities, skipped) = self.capabilities(&server, listed);
                    let ids: Vec<String> = capabilities
                        .iter()
                        .map(|tool| tool.descriptor().id.clone())
                        .collect();
                    let registered = self
                        .registry
                        .unregister_capabilities(&ids)
                        .and_then(|()| self.registry.register_batch(vec![], capabilities, vec![]));
                    let entry = live.get_mut(&server.id).expect("current entry");
                    match registered {
                        Ok(()) => {
                            entry.status = McpServerStatus {
                                health: if skipped.is_empty() {
                                    McpHealth::Supported
                                } else {
                                    McpHealth::Degraded
                                },
                                tools: ids,
                                skipped,
                                error: None,
                            };
                            entry.connection = Some(Arc::new(connection));
                            None
                        }
                        Err(error) => {
                            entry.status = McpServerStatus {
                                error: Some(error.to_string()),
                                ..McpServerStatus::of(McpHealth::Unsupported)
                            };
                            Some(connection)
                        }
                    }
                }
                Ok((connection, _)) => Some(connection),
                Err(error) => {
                    if let Some(entry) = live.get_mut(&server.id).filter(|_| current) {
                        entry.status = McpServerStatus {
                            error: Some(error.to_string()),
                            ..McpServerStatus::of(McpHealth::Unsupported)
                        };
                    }
                    None
                }
            }
        };
        if let Some(connection) = to_close {
            connection.close().await;
        }
    }

    /// A session that ended: its tools leave and the server reports why.
    fn lost(&self, server: &str, generation: u64, connection: &McpConnection) {
        let Ok(mut live) = self.live.lock() else { return };
        let Some(entry) = live.get_mut(server).filter(|entry| entry.generation == generation) else {
            return;
        };
        self.withdraw(&entry.status.tools);
        let mut error = "MCP 服务器的连接已断开；请刷新以重新连接".to_string();
        if let Some(tail) = connection.stderr_tail() {
            error.push_str(&format!("\n服务器输出：{tail}"));
        }
        entry.connection = None;
        entry.status = McpServerStatus {
            error: Some(error),
            ..McpServerStatus::of(McpHealth::Unsupported)
        };
    }

    fn withdraw(&self, ids: &[String]) {
        if let Err(error) = self.registry.unregister_capabilities(ids) {
            tracing::warn!("Could not withdraw MCP tools: {error}");
        }
    }

    /// The usable tools as capabilities, and the skipped ones with reasons.
    fn capabilities(
        self: &Arc<Self>,
        server: &McpServer,
        listed: Vec<ListedTool>,
    ) -> (Vec<Arc<dyn Capability>>, Vec<McpSkippedTool>) {
        let mut skipped = Vec::new();
        let mut usable = Vec::new();
        for tool in listed {
            let problem = if tool.name.is_empty() || tool.name.len() > 128 {
                Some("工具名称为空或过长".to_string())
            } else if tool.input_schema["type"] != "object" {
                Some("参数结构不是对象".to_string())
            } else {
                crate::service::agent::tool_schema::check_schema(&tool.input_schema)
                    .err()
                    .map(|error| format!("参数结构无法校验：{error}"))
            };
            match problem {
                Some(reason) => skipped.push(McpSkippedTool {
                    name: tool.name.chars().take(128).collect(),
                    reason,
                }),
                None => usable.push(tool),
            }
        }
        let names: Vec<String> = usable.iter().map(|tool| tool.name.clone()).collect();
        let parts = crate::service::stardust::tools::function_names(&names);
        let capabilities = usable
            .into_iter()
            .zip(parts)
            .map(|(tool, part)| {
                let id = format!("capability.mcp.{}.{part}", server.id);
                let name: String = tool.title.clone().unwrap_or_else(|| tool.name.clone()).chars().take(80).collect();
                let description: String = if tool.description.trim().is_empty() {
                    format!("MCP 工具 {}", tool.name)
                } else {
                    tool.description.chars().take(1024).collect()
                };
                Arc::new(McpTool {
                    metadata: ObjectMetadata::new(&id, ObjectType::Capability, &name),
                    descriptor: CapabilityDescriptor {
                        id: id.clone(),
                        kind: CapabilityKind::Custom("mcp_tool".into()),
                        name,
                        description,
                        input_schema: tool.input_schema,
                        output_schema: json!({"type": "object"}),
                        // Annotations are hints; an MCP tool is never treated as read-only.
                        extra: json!({"agent_usable": true, "sensitivity": "dangerous",
                            "requires_grant": true,
                            "mcp": {"server": server.id, "serverName": server.name, "tool": tool.name}}),
                    },
                    service: Arc::downgrade(self),
                    server: server.id.clone(),
                    tool: tool.name,
                }) as Arc<dyn Capability>
            })
            .collect();
        (capabilities, skipped)
    }
}

/// One tool of a connected server.
struct McpTool {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    service: Weak<McpService>,
    server: String,
    tool: String,
}
impl AppObject for McpTool {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}
impl Capability for McpTool {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let service = self
                .service
                .upgrade()
                .ok_or_else(|| not_connected(&self.server))?;
            Ok(CapabilityOutput {
                payload: service.call(&self.server, &self.tool, input.payload).await?,
                artifacts: vec![],
            })
        })
    }
}

fn close_later(connection: Option<Arc<McpConnection>>) {
    let Some(connection) = connection else { return };
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => {
            handle.spawn(async move {
                if let Ok(connection) = Arc::try_unwrap(connection) {
                    connection.close().await;
                }
            });
        }
        Err(_) => drop(connection),
    }
}

fn not_connected(server: &str) -> AppError {
    AppError::Unsupported(format!("MCP 服务器「{server}」未连接"))
}

fn lock_error<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("MCP service lock poisoned".into())
}

#[cfg(test)]
mod tests;
