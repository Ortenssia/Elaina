use super::*;
use crate::domain::stardust::mcp::McpTransport;
use serde_json::Value;

/// Connects every server to an in-process fixture, except `broken`.
fn fixture_connector() -> McpConnector {
    Arc::new(|server: McpServer| {
        Box::pin(async move {
            if server.id == "broken" {
                return Err(AppError::Unsupported("fixture could not start".into()));
            }
            let (client, fixture) = tokio::io::duplex(64 * 1024);
            let (fixture_read, fixture_write) = tokio::io::split(fixture);
            tokio::spawn(crate::infra::mcp::fixture::serve(fixture_read, fixture_write));
            let (read, write) = tokio::io::split(client);
            McpConnection::connect_io(read, write, Duration::from_secs(5)).await
        })
    })
}

fn draft(enabled: bool, timeout_seconds: u32) -> McpServerDraft {
    McpServerDraft {
        name: "Fixture".into(),
        enabled,
        timeout_seconds,
        transport: McpTransport::Stdio {
            command: "fixture".into(),
            args: vec![],
            cwd: None,
            env: vec![],
        },
    }
}

async fn settled(service: &McpService, id: &str) -> McpServerView {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let view = service
                .servers()
                .unwrap()
                .into_iter()
                .find(|view| view.server.id == id)
                .unwrap();
            if view.status.health != McpHealth::Connecting {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the server did not settle")
}

async fn run(registry: &ObjectRegistry, id: &str, payload: Value) -> Result<Value> {
    let capability = registry.get_capability(id)?.expect("registered tool");
    Ok(capability
        .execute(CapabilityInput {
            payload,
            context: json!({}),
        })
        .await?
        .payload)
}

#[tokio::test]
async fn servers_register_their_usable_tools_and_withdraw_them_when_they_go() {
    let store = Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
    let registry = Arc::new(ObjectRegistry::new());
    let service = McpService::new(store, registry.clone(), Some(fixture_connector()));
    service.create("fixture", &draft(true, 1)).unwrap();
    let view = settled(&service, "fixture").await;
    assert_eq!(view.status.health, McpHealth::Degraded, "{:?}", view.status);
    assert_eq!(
        view.status.skipped.iter().map(|tool| tool.name.as_str()).collect::<Vec<_>>(),
        ["linked"]
    );
    assert!(view.status.skipped[0].reason.contains("$defs"), "{}", view.status.skipped[0].reason);
    for id in ["capability.mcp.fixture.echo", "capability.mcp.fixture.read_file_"] {
        assert!(view.status.tools.contains(&id.to_string()), "{id} missing");
    }
    let echo = registry
        .get_capability("capability.mcp.fixture.echo")
        .unwrap()
        .unwrap();
    let extra = &echo.descriptor().extra;
    assert_eq!((extra["requires_grant"].clone(), extra["sensitivity"].clone()), (json!(true), json!("dangerous")));
    assert_eq!(extra["mcp"]["tool"], "echo");
    assert!(extra.get("read_only").is_none(), "an MCP tool was marked read-only");

    let echoed = run(&registry, "capability.mcp.fixture.echo", json!({"text": "hi"})).await.unwrap();
    assert_eq!(echoed["result"]["text"], "echo: hi");
    let renamed = run(&registry, "capability.mcp.fixture.read_file_", json!({})).await.unwrap();
    assert_eq!(renamed["result"]["text"], "read", "a renamed tool must call its original name");
    assert_eq!(run(&registry, "capability.mcp.fixture.fail", json!({})).await.unwrap()["status"], "failed");
    let slow = run(&registry, "capability.mcp.fixture.wait", json!({"ms": 3000})).await;
    assert!(matches!(slow, Err(AppError::Api(message)) if message.contains("unknown")));

    let disabled = service.save("fixture", 1, &draft(false, 60)).unwrap();
    assert_eq!(disabled.status.health, McpHealth::Disabled);
    assert!(registry.get_capability("capability.mcp.fixture.echo").unwrap().is_none());
    assert!(matches!(
        service.call("fixture", "echo", json!({"text": "x"})).await,
        Err(AppError::Unsupported(_))
    ));

    service.save("fixture", 2, &draft(true, 60)).unwrap();
    assert_eq!(settled(&service, "fixture").await.status.health, McpHealth::Degraded);
    assert!(registry.get_capability("capability.mcp.fixture.echo").unwrap().is_some());
    service.refresh("fixture").unwrap();
    assert_eq!(settled(&service, "fixture").await.status.health, McpHealth::Degraded);
    service.delete("fixture", 3).unwrap();
    assert!(registry.get_capability("capability.mcp.fixture.echo").unwrap().is_none());
    assert!(service.servers().unwrap().is_empty());

    service.create("broken", &draft(true, 60)).unwrap();
    let broken = settled(&service, "broken").await;
    assert_eq!(broken.status.health, McpHealth::Unsupported);
    assert!(broken.status.error.unwrap().contains("could not start"));
    assert!(broken.status.tools.is_empty());
}
