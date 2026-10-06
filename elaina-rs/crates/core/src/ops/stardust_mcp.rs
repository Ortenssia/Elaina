//! Hidden acceptance for MCP servers: this executable as a stdio fixture
//! server and a loopback streamable HTTP fixture, both reached through the
//! production Settings commands, with a tool approved inside a chat answer.
use super::stardust_workbench::{
    allow_tools, answer, answer_delta, command, read_topic, send, settled, write, Server,
};
use crate::domain::stardust::workbench::{ChatResponseStatus, ChatToolStatus, ChatTopic};
use crate::interface::capability::CapabilityInput;
use crate::interface::command::CommandKind;
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::time::Duration;

const TOKEN_VARIABLE: &str = "ELAINA_MCP_FIXTURE_TOKEN";
const WRONG_TOKEN_VARIABLE: &str = "ELAINA_MCP_FIXTURE_WRONG_TOKEN";

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!("Stardust MCP fixture: {message}")))
    }
}

/// The server's view once it has finished connecting.
async fn settled_server(runtime: &AppRuntime, id: &str) -> Result<Value> {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let servers = command(
                runtime,
                CommandKind::SettingsRead,
                json!({"scope": "stardust_mcp_servers"}),
            )
            .await?;
            let server = servers
                .as_array()
                .and_then(|servers| servers.iter().find(|server| server["id"] == id))
                .cloned()
                .ok_or_else(|| AppError::Other(format!("MCP server {id} is not listed")))?;
            if server["status"]["health"] != "connecting" {
                return Ok::<_, AppError>(server);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other(format!("MCP server {id} did not connect")))?
}

async fn execute(runtime: &AppRuntime, id: &str, payload: Value) -> Result<Value> {
    let capability = runtime
        .registry
        .get_capability(id)?
        .ok_or_else(|| AppError::Other(format!("{id} is not registered")))?;
    Ok(capability
        .execute(CapabilityInput {
            payload,
            context: json!({}),
        })
        .await?
        .payload)
}

fn has_tool(server: &Value, id: &str) -> bool {
    server["status"]["tools"]
        .as_array()
        .is_some_and(|tools| tools.iter().any(|tool| tool == id))
}

/// A chat answer calls the stdio server's echo tool; the user allows it once.
async fn approved_echo(runtime: &AppRuntime, server: &mut Server) -> Result<()> {
    allow_tools(runtime, &["capability.mcp.fixture_stdio.echo"]).await?;
    let topic: ChatTopic = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_create","purpose":"chat","title":"MCP fixture","assistant_id":"default"}),
        )
        .await?,
    )?;
    send(
        runtime,
        &topic.id,
        "Echo through MCP",
        json!([{"provider":"chat-fixture","model":"tool-model"}]),
        Value::Null,
    )
    .await?;
    let first = server.next().await?;
    require(
        first.body["tools"][0]["function"]["name"] == "mcp_fixture_stdio_echo",
        "the answer did not offer the MCP tool under a valid name",
    )?;
    answer_delta(
        first,
        json!({"tool_calls":[{"index":0,"id":"call-mcp","type":"function",
            "function":{"name":"mcp_fixture_stdio_echo","arguments":"{\"text\":\"SMOKE\"}"}}]}),
        Some("tool_calls"),
    )
    .await?;
    let (response_id, tool_id) = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let topic = read_topic(runtime, &topic.id).await?;
            let answer = &topic.exchanges[0].responses[0];
            if let Some(call) = answer.tool_calls.first() {
                if call.status == ChatToolStatus::PendingApproval {
                    return Ok::<_, AppError>((answer.id.clone(), call.id.clone()));
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("The MCP call did not wait for approval".into()))??;
    write(
        runtime,
        json!({"action":"stardust_chat_tool_decision","topic_id":topic.id,
            "response_id":response_id,"tool_id":tool_id,"decision":"once"}),
    )
    .await?;
    let receipt = server.next().await?;
    require(
        receipt.body["messages"].to_string().contains("echo: SMOKE"),
        "the MCP receipt did not reach the model",
    )?;
    answer(receipt, "Echoed through MCP.").await?;
    let done = settled(runtime, &topic.id).await?;
    let response = &done.exchanges[0].responses[0];
    require(
        response.status == ChatResponseStatus::Completed
            && response.tool_calls[0].status == ChatToolStatus::Completed
            && response.tool_calls[0].name == "capability.mcp.fixture_stdio.echo",
        "the approved MCP call was not stored as completed",
    )?;
    write(runtime, json!({"action":"stardust_chat_delete","topic_id":topic.id})).await?;
    allow_tools(runtime, &[]).await
}

pub(super) async fn run(runtime: &AppRuntime, server: &mut Server) -> Result<()> {
    let token = crate::interface::new_protocol_id("mcp-token");
    std::env::set_var(TOKEN_VARIABLE, &token);
    std::env::set_var(WRONG_TOKEN_VARIABLE, "not-the-token");
    let executable = std::env::current_exe()?.to_string_lossy().into_owned();
    write(
        runtime,
        json!({"action":"stardust_mcp_server_create","id":"fixture_stdio","server":{
            "name":"Fixture (stdio)","enabled":true,"timeoutSeconds":20,
            "transport":{"kind":"stdio","command":executable,"args":["--mcp-fixture-server"],
                "env":[{"name":"FIXTURE_TOKEN","from":TOKEN_VARIABLE}]}}}),
    )
    .await?;
    let stdio = settled_server(runtime, "fixture_stdio").await?;
    require(
        stdio["status"]["health"] == "degraded"
            && stdio["status"]["skipped"][0]["name"] == "linked"
            && has_tool(&stdio, "capability.mcp.fixture_stdio.echo")
            && has_tool(&stdio, "capability.mcp.fixture_stdio.read_file_"),
        &format!("the stdio server's tools are wrong: {}", stdio["status"]),
    )?;
    let environment = execute(runtime, "capability.mcp.fixture_stdio.environment", json!({})).await?;
    let names = environment["result"]["structured"]["names"].to_string();
    require(
        names.contains("\"FIXTURE_TOKEN\"")
            && !names.contains(TOKEN_VARIABLE)
            && !names.contains("ELAINA_DATABASE_URL"),
        "the stdio server saw variables its definition did not name",
    )?;
    approved_echo(runtime, server).await?;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/mcp", listener.local_addr()?);
    let http_fixture = tokio::spawn(crate::infra::mcp::fixture::serve_http(listener, token));
    for (id, variable) in [("fixture_http", TOKEN_VARIABLE), ("fixture_http_denied", WRONG_TOKEN_VARIABLE)] {
        write(
            runtime,
            json!({"action":"stardust_mcp_server_create","id":id,"server":{
                "name":id,"enabled":true,
                "transport":{"kind":"http","url":url,"bearerTokenFrom":variable}}}),
        )
        .await?;
    }
    let http = settled_server(runtime, "fixture_http").await?;
    let denied = settled_server(runtime, "fixture_http_denied").await?;
    require(
        http["status"]["health"] == "degraded"
            && has_tool(&http, "capability.mcp.fixture_http.echo")
            && denied["status"]["health"] == "unsupported",
        &format!(
            "the HTTP servers are wrong: {} / {}",
            http["status"], denied["status"]
        ),
    )?;
    let echoed = execute(runtime, "capability.mcp.fixture_http.echo", json!({"text":"HTTP"})).await?;
    require(echoed["result"]["text"] == "echo: HTTP", "the HTTP call failed")?;

    let draft = json!({"name":stdio["name"],"enabled":false,"timeoutSeconds":stdio["timeoutSeconds"],
        "transport":stdio["transport"]});
    write(
        runtime,
        json!({"action":"stardust_mcp_server_save","id":"fixture_stdio","expected_revision":1,"server":draft}),
    )
    .await?;
    let catalog = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_chat_tool_catalog"}),
    )
    .await?
    .to_string();
    require(
        !catalog.contains("capability.mcp.fixture_stdio.")
            && catalog.contains("capability.mcp.fixture_http.echo")
            && catalog.contains("\"source\":\"mcp\""),
        "disabling a server left its tools, or the catalog lost the other server",
    )?;
    for (id, revision) in [("fixture_stdio", 2), ("fixture_http", 1), ("fixture_http_denied", 1)] {
        write(
            runtime,
            json!({"action":"stardust_mcp_server_delete","id":id,"expected_revision":revision}),
        )
        .await?;
    }
    http_fixture.abort();
    require(
        runtime
            .registry
            .get_capability("capability.mcp.fixture_http.echo")?
            .is_none(),
        "deleting a server left its tools",
    )?;
    std::env::remove_var(TOKEN_VARIABLE);
    std::env::remove_var(WRONG_TOKEN_VARIABLE);
    Ok(())
}
