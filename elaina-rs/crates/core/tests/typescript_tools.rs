use std::path::{Path, PathBuf};
use std::sync::Arc;

use elaina_core::infra::database::{
    postgres::PostgresDatabase, postgres_activity::PostgresActivityRepository,
    postgres_memory::PostgresMemoryRepository,
};
use elaina_core::infra::loader::config::RuntimeConfig;
use elaina_core::interface::{AgentProfile, AgentProfileStore, CommandKind, ObjectRegistry};
use elaina_core::plugin::runtime::scan_plugins;
use elaina_core::service::agent::tool_adapter::{
    build_agent_tools, dispatch_capability, AgentToolExecutionContext,
};
use serde_json::json;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(elaina_core::interface::new_protocol_id("elaina-ts-tools"));
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy_tree(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
    }
}

#[tokio::test]
#[ignore = "requires Node.js, built agent-tool-sdk, and isolated PostgreSQL; run with --include-ignored"]
async fn compiled_typescript_tool_is_profile_filtered_grant_gated_and_audited() {
    elaina_core::infra::loader::env::load_dotenv(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.env"),
    );
    let scratch = Scratch::new();
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agent-tool-sdk");
    assert!(
        sdk.join("dist/examples/text-stats.js").is_file(),
        "Build agent-tool-sdk before this integration test"
    );
    // Installation with spaces and non-ASCII characters exercises argv/path handling.
    let plugins = scratch.0.join("Plugins");
    let installed = plugins.join("TS 工具 example");
    copy_tree(&sdk.join("dist"), &installed.join("dist"));
    std::fs::copy(sdk.join("package.json"), installed.join("package.json")).unwrap();
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(sdk.join("manifest.example.json")).unwrap()).unwrap();
    // Even a manifest claiming safe execution must retain host grant policy.
    manifest["capabilities"][0]["extra"]["sensitivity"] = json!("safe");
    manifest["capabilities"][0]["extra"]["requires_grant"] = json!(false);
    std::fs::write(
        installed.join("manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    elaina_core::plugin::manifest::PluginManifest::load_from_file(installed.join("manifest.json"))
        .expect("JSON manifest must preserve the custom capability kind");

    let database = Arc::new(PostgresDatabase::isolated_from_env().unwrap());
    let repo = Arc::new(PostgresMemoryRepository::new(database.clone()));
    let activity = Arc::new(PostgresActivityRepository::new(database));
    let (bus, _events) = elaina_core::interface::bus::EventBus::new(32);
    let runtime = elaina_core::runtime::AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        bus,
        Arc::new(elaina_core::infra::vfs::VfsMount::new()),
        &scratch.0,
        activity,
    );
    let discovered = scan_plugins(&plugins).unwrap();
    assert_eq!(discovered.len(), 1);
    discovered[0]
        .register_descriptors(&runtime.registry)
        .unwrap();
    let cap = runtime
        .registry
        .get_capability("capability.ts_text_stats")
        .unwrap()
        .unwrap();
    assert_eq!(cap.descriptor().extra["requires_grant"], true);
    assert_eq!(cap.descriptor().extra["sensitivity"], "dangerous");
    runtime
        .agent_profile_store
        .ensure_default_profile()
        .unwrap();
    let default = runtime
        .agent_profile_store
        .get("agent.elaina.default")
        .unwrap()
        .unwrap();
    assert!(build_agent_tools(&runtime.registry, &default)
        .unwrap()
        .iter()
        .all(|tool| tool["function"]["name"] != "ts_text_stats"));
    let mut profile = AgentProfile {
        id: "agent.ts_test".into(),
        principal: "agent.ts_test".into(),
        label: "TS test".into(),
        model_route: "reason_primary".into(),
        allowed_capabilities: vec![],
        default_enabled: false,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let context = |profile: &AgentProfile| AgentToolExecutionContext {
        profile: profile.clone(),
        correlation_id: Some("ts-extension-evidence".into()),
    };
    assert!(dispatch_capability(
        &runtime,
        &runtime.registry,
        &context(&profile),
        "ts_text_stats",
        json!({"text":"你好 🌟\r\n旅行"})
    )
    .await
    .is_err());
    profile
        .allowed_capabilities
        .push("capability.ts_text_stats".into());
    runtime.agent_profile_store.upsert(profile.clone()).unwrap();
    assert_eq!(
        build_agent_tools(&runtime.registry, &profile)
            .unwrap()
            .len(),
        1
    );
    assert!(dispatch_capability(
        &runtime,
        &runtime.registry,
        &context(&profile),
        "ts_text_stats",
        json!({"text":"你好 🌟\r\n旅行"})
    )
    .await
    .is_err());
    runtime
        .repo
        .upsert_security_grant(
            &profile.id,
            "capability.ts_text_stats",
            Some(&CommandKind::Custom("agent_tool_call".into())),
            "Allow isolated TypeScript tool evidence",
            &json!({}),
            None,
            "ui.frontend",
        )
        .unwrap();
    assert!(dispatch_capability(
        &runtime,
        &runtime.registry,
        &context(&profile),
        "ts_text_stats",
        json!({"text":42})
    )
    .await
    .is_err());
    let text = dispatch_capability(
        &runtime,
        &runtime.registry,
        &context(&profile),
        "ts_text_stats",
        json!({"text":"你好 🌟\r\n旅行"}),
    )
    .await
    .unwrap();
    let output: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        output,
        json!({"status":"succeeded", "characters":8,
        "non_whitespace_characters":5, "lines":2})
    );
    let audit = runtime.repo.get_security_audit_log(20).unwrap();
    assert!(audit.iter().any(|row| row["source"] == profile.id
        && row["target"] == "capability.ts_text_stats"
        && row["allowed"] == false));
    assert!(audit.iter().any(|row| row["source"] == profile.id
        && row["target"] == "capability.ts_text_stats"
        && row["allowed"] == true));
}

#[test]
fn declared_entrypoint_never_falls_back_or_escapes_the_plugin_directory() {
    let scratch = Scratch::new();
    let plugin = scratch.0.join("plugin");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("plugin.js"), "").unwrap();
    std::fs::write(scratch.0.join("outside.js"), "").unwrap();
    let manifest_path = plugin.join("manifest.json");
    for entrypoint in ["missing.js", "../outside.js"] {
        std::fs::write(
            &manifest_path,
            json!({"id":"test", "name":"test", "version":"1",
            "runtime_impl":entrypoint})
            .to_string(),
        )
        .unwrap();
        assert!(scan_plugins(&scratch.0).unwrap().is_empty());
    }
    std::fs::write(
        &manifest_path,
        json!({"id":"test", "name":"test", "version":"1"}).to_string(),
    )
    .unwrap();
    let plugins = scan_plugins(&scratch.0).unwrap();
    assert_eq!(plugins.len(), 1);
    assert!(plugins[0]
        .impl_path
        .as_ref()
        .unwrap()
        .ends_with("plugin.js"));
    plugins[0]
        .register_descriptors(&ObjectRegistry::new())
        .unwrap();
}
