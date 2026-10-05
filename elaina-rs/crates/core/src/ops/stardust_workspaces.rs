//! Actual settings-command acceptance, confined to the reliability fixture root.
use crate::infra::blob_store::content_hash as hash;
use crate::infra::loader::config::{load_runtime_config, save_runtime_config_vfs};
use crate::interface::{
    command::{AppCommand, CommandKind},
    new_protocol_id,
    stardust_drawing::*,
};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{io::Cursor, path::Path};

fn require(ok: bool, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust workspace fixture: {message}"
        )))
    }
}
async fn command(runtime: &AppRuntime, kind: CommandKind, payload: Value) -> Result<Value> {
    let stage = command_stage(&payload);
    let result = runtime
        .dispatch(
            AppCommand::new(
                new_protocol_id("workspace-smoke"),
                "ui.frontend",
                "runtime.elaina",
                kind,
            )
            .with_payload(payload),
        )
        .await
        .map_err(|error| {
            AppError::Other(format!("Stardust workspace fixture [{stage}]: {error}"))
        })?;
    require(
        result.ok,
        &format!("[{stage}] command failed: {:?}", result.error),
    )?;
    Ok(result.payload)
}
async fn read(runtime: &AppRuntime, scope: &str) -> Result<Value> {
    command(runtime, CommandKind::SettingsRead, json!({"scope":scope})).await
}
async fn write(runtime: &AppRuntime, payload: Value) -> Result<Value> {
    command(runtime, CommandKind::SettingsWrite, payload).await
}
fn command_stage(payload: &Value) -> String {
    let action = payload
        .get("action")
        .or_else(|| payload.get("scope"))
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    if let Some(catalog) = payload.get("catalog") {
        format!(
            "{action}; expected={}, supplied={}, selected={}",
            payload["expected_revision"], catalog["revision"], catalog["selectedId"]
        )
    } else {
        action.into()
    }
}
async fn rejected(
    runtime: &AppRuntime,
    root: &Path,
    payload: Value,
    expected_error: &str,
) -> Result<()> {
    let stage = command_stage(&payload);
    let before = std::fs::read(root.join("Config/setting.yaml"))?;
    let chat_before = read(runtime, "stardust_chat_workspaces").await?;
    let result = runtime
        .dispatch(
            AppCommand::new(
                new_protocol_id("workspace-reject"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(payload),
        )
        .await;
    // Direct AppRuntime calls may return the domain error, while a transport
    // wraps the same rejection in CommandResult. Both are truthful rejection;
    // the expected category/message still has to match this exact negative case.
    let error = match result {
        Err(error) => error.to_string(),
        Ok(result) if !result.ok => format!("{:?}", result.error),
        Ok(_) => {
            return Err(AppError::Other(format!(
                "Stardust workspace fixture [{stage}]: stale/invalid command succeeded"
            )))
        }
    };
    require(
        error.contains(expected_error),
        &format!("[{stage}] unexpected rejection: {error}; expected '{expected_error}'"),
    )?;
    require(
        before == std::fs::read(root.join("Config/setting.yaml"))?,
        &format!("[{stage}] rejected command changed settings bytes"),
    )?;
    require(
        chat_before == read(runtime, "stardust_chat_workspaces").await?,
        &format!("[{stage}] rejected command changed the stored chat catalog"),
    )
}
fn without_catalogs(mut config: Value) -> Value {
    let workbench = config["stardust"]["workbench"]
        .as_object_mut()
        .expect("typed workbench");
    workbench.remove("chatWorkspaces");
    workbench.remove("drawingWorkspaces");
    config
}
fn decoded(export: &Value) -> Result<Vec<u8>> {
    STANDARD
        .decode(
            export["base64"]
                .as_str()
                .ok_or_else(|| AppError::Other("missing export bytes".into()))?,
        )
        .map_err(|e| AppError::Parse(e.to_string()))
}
pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let baseline = load_runtime_config(&root.join("Config"))?;
    let mut thread_id = None;
    let mut job_id = None;
    let result=async {
        let original=read(runtime,"runtime_config").await?;
        let original_chat=read(runtime,"stardust_chat_workspaces").await?;
        let mut chat=original_chat.clone();let mut workspace=chat["workspaces"][0].clone();
        workspace["id"]=json!("native-chat-workspace");workspace["name"]=json!("原始记录导出工作区");workspace["revision"]=json!(1);
        workspace["settings"]["systemPrompt"]=json!("  workspace prompt literal\n");workspace["display"]["fontSize"]=json!(20);workspace["display"]["codeWrap"]=json!(true);
        workspace["outputDirectory"]=json!(root.to_string_lossy());
        chat["workspaces"].as_array_mut().unwrap().push(workspace);chat["selectedId"]=json!("native-chat-workspace");
        let saved_chat=write(runtime,json!({"action":"stardust_chat_workspaces_save","catalog":chat,"expected_revision":original_chat["revision"]})).await?;
        require(saved_chat["revision"].as_u64()==original_chat["revision"].as_u64().map(|n|n+1),"chat catalog revision did not advance")?;
        rejected(runtime,root,json!({"action":"stardust_chat_workspaces_save","catalog":chat,"expected_revision":original_chat["revision"]}),"工作区设置已被其他操作修改").await?;
        let mut invalid=saved_chat.clone();invalid["workspaces"][0]["display"]["fontSize"]=json!(1000);
        rejected(runtime,root,json!({"action":"stardust_chat_workspaces_save","catalog":invalid,"expected_revision":saved_chat["revision"]}),"无效的聊天显示设置").await?;
        let original_drawing=read(runtime,"stardust_drawing_workspaces").await?;
        let mut drawing=original_drawing.clone();let mut workspace=drawing["workspaces"][0].clone();
        workspace["id"]=json!("native-drawing-workspace");workspace["name"]=json!("原始图片工作区");workspace["revision"]=json!(1);workspace["options"]=json!({"size":"1024x1024","quality":"high"});
        workspace["outputDirectory"]=json!(root.to_string_lossy());drawing["workspaces"].as_array_mut().unwrap().push(workspace);
        let mut unrelated=drawing["workspaces"][0].clone();unrelated["id"]=json!("native-other-drawing-workspace");unrelated["name"]=json!("其他图片工作区");unrelated["revision"]=json!(1);drawing["workspaces"].as_array_mut().unwrap().push(unrelated);
        drawing["selectedId"]=json!("native-drawing-workspace");
        let saved_drawing=write(runtime,json!({"action":"stardust_drawing_workspaces_save","catalog":drawing,"expected_revision":original_drawing["revision"]})).await?;
        let after=read(runtime,"runtime_config").await?;
        require(without_catalogs(original.clone())==without_catalogs(after.clone()),"workspace save touched unrelated domains")?;
        require(read(runtime,"stardust_chat_workspaces").await?==saved_chat,"drawing write erased chat catalog")?;
        let reopened=serde_json::to_value(load_runtime_config(&root.join("Config"))?)?;
        require(reopened==after,"settings reopen differs from authoritative publication")?;
        let mut global=after["stardust"].clone();global["workbench"]["chatWorkspaces"]=original_chat;global["workbench"]["drawingWorkspaces"]=original_drawing;
        let global=write(runtime,json!({"action":"save_stardust_config","stardust":global,"expected_stardust":after["stardust"]})).await?;
        require(global["stardust"]["workbench"].get("chatWorkspaces").is_none() && global["stardust"]["workbench"].get("drawingWorkspaces").is_none() && read(runtime,"stardust_chat_workspaces").await?==saved_chat && read(runtime,"stardust_drawing_workspaces").await?==saved_drawing,"global editor overwrote catalog owner preferences")?;
        let settings_file=std::fs::read_to_string(root.join("Config/setting.yaml"))?;
        require(!settings_file.contains("chatWorkspaces") && !settings_file.contains("drawingWorkspaces"),"settings file still carries a workspace catalog")?;
        let thread=write(runtime,json!({"action":"stardust_chat_create","purpose":"chat","title":"原始导出 <script>alert(1)</script>","workspace_id":"native-chat-workspace","workspace_revision":1})).await?;
        let id=thread["id"].as_str().ok_or_else(||AppError::Other("missing thread id".into()))?.to_string();thread_id=Some(id.clone());
        require(thread["workspaceId"]=="native-chat-workspace" && thread["settings"]["systemPrompt"]=="  workspace prompt literal\n","chat admission did not capture workspace/default snapshot")?;
        rejected(runtime,root,json!({"action":"stardust_chat_create","purpose":"chat","title":"must not create","workspace_id":"missing-workspace"}),"不存在").await?;
        let mut original_json_export=None;
        for format in ["markdown","json","html"] {
            let export=write(runtime,json!({"action":"stardust_chat_export","thread_id":id,"format":format,"expected_revision":thread["revision"]})).await?;
            let bytes=decoded(&export)?;
            require(export["sourceId"]==id && export["sourceRevision"]==thread["revision"] && export["outputDirectory"]==root.to_string_lossy().as_ref(),"chat export identity/directory mismatch")?;
            if format=="json" {require(serde_json::from_slice::<Value>(&bytes)?==thread,"JSON export differs from durable thread")?;original_json_export=Some(bytes.clone());}
            if format=="html" {let html=std::str::from_utf8(&bytes).map_err(|e|AppError::Parse(e.to_string()))?;require(!html.contains("<script>") && html.contains("&lt;script&gt;"),"HTML export allowed active source markup")?;}
        }
        let now=chrono::Utc::now().to_rfc3339();let id=new_protocol_id("workspace-drawing");job_id=Some(id.clone());
        let store=runtime.stardust.workbench_store()?;
        store.insert_drawing_job(&DrawingJob {id:id.clone(),workspace_id:"native-drawing-workspace".into(),prompt:"owned fixture original".into(),route:DrawingRoute {provider:"local-fixture".into(),model:"fixture-image".into()},options:DrawingOptions::default(),status:DrawingStatus::Queued,seq:0,revision:1,error:None,artifact:None,created_at:now.clone(),updated_at:now})?;
        let mut bytes=Cursor::new(Vec::new());image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(2,1,image::Rgba([40,80,160,255]))).write_to(&mut bytes,image::ImageFormat::Png).map_err(|e|AppError::Other(e.to_string()))?;
        let bytes=bytes.into_inner();let artifact=DrawingArtifact {mime_type:"image/png".into(),width:2,height:1,content_hash:hash(&bytes),byte_len:bytes.len()};store.complete_drawing_job(&id,&bytes,artifact)?;
        let original_job=command(runtime,CommandKind::SettingsRead,json!({"scope":"stardust_drawing_job","job_id":id})).await?;
        let export=write(runtime,json!({"action":"stardust_drawing_export_original","job_id":id,"workspace_id":"native-drawing-workspace","expected_revision":original_job["revision"]})).await?;
        require(decoded(&export)?==bytes && export["mimeType"]=="image/png" && export["sourceId"]==id && export["sourceRevision"]==original_job["revision"],"image export changed original encoded bytes/source")?;
        rejected(runtime,root,json!({"action":"stardust_drawing_export_original","job_id":id,"workspace_id":"default"}),"图片不属于").await?;
        let mut without_drawing_workspace=saved_drawing.clone();without_drawing_workspace["workspaces"].as_array_mut().unwrap().retain(|w|w["id"]!="native-drawing-workspace");without_drawing_workspace["selectedId"]=json!("default");
        let default_drawing_directory=without_drawing_workspace["workspaces"].as_array().unwrap().iter().find(|w|w["id"]=="default").unwrap()["outputDirectory"].clone();
        write(runtime,json!({"action":"stardust_drawing_workspaces_save","catalog":without_drawing_workspace,"expected_revision":saved_drawing["revision"]})).await?;
        let retained_job=command(runtime,CommandKind::SettingsRead,json!({"scope":"stardust_drawing_job","job_id":id})).await?;
        require(retained_job==original_job,"removed drawing workspace changed immutable job")?;
        for owner in ["native-drawing-workspace","default"] {
            let orphan_image_export=write(runtime,json!({"action":"stardust_drawing_export_original","job_id":id,"workspace_id":owner,"expected_revision":original_job["revision"]})).await?;
            require(decoded(&orphan_image_export)?==bytes && orphan_image_export["sourceId"]==id && orphan_image_export["sourceRevision"]==original_job["revision"] && orphan_image_export["mimeType"]=="image/png" && orphan_image_export["outputDirectory"]==default_drawing_directory,"orphan drawing export changed bytes/source/fallback directory")?;
        }
        rejected(runtime,root,json!({"action":"stardust_drawing_export_original","job_id":id,"workspace_id":"native-other-drawing-workspace","expected_revision":original_job["revision"]}),"图片不属于").await?;
        require(command(runtime,CommandKind::SettingsRead,json!({"scope":"stardust_drawing_job","job_id":id})).await?==original_job,"orphan export changed immutable job")?;
        let mut without_workspace=saved_chat.clone();without_workspace["workspaces"].as_array_mut().unwrap().retain(|w|w["id"]!="native-chat-workspace");without_workspace["selectedId"]=json!("default");
        write(runtime,json!({"action":"stardust_chat_workspaces_save","catalog":without_workspace,"expected_revision":saved_chat["revision"]})).await?;
        let preserved=command(runtime,CommandKind::SettingsRead,json!({"scope":"stardust_chat_thread","thread_id":thread_id})).await?;
        require(preserved==thread,"removed workspace changed historical thread")?;
        let orphan_export=write(runtime,json!({"action":"stardust_chat_export","thread_id":thread_id,"format":"json","expected_revision":thread["revision"]})).await?;
        require(orphan_export["sourceId"]==thread["id"] && orphan_export["sourceRevision"]==thread["revision"],"orphan workspace export source/revision changed")?;
        // Compare the same authoritative serializer before/after removal. A
        // transport Value may order JSON object keys differently from ChatThread.
        let original_json_export=original_json_export.ok_or_else(||AppError::Other("workspace fixture did not capture original JSON export".into()))?;
        require(decoded(&orphan_export)?==original_json_export,"orphan workspace JSON export changed after preference removal")?;
        Ok::<Value,AppError>(json!({"named_workspaces_persisted":true,"catalog_cas_stale_byte_identical":true,"display_validation":true,"owner_isolation":true,"authoritative_reopen":true,"global_editor_preserves_catalogs":true,"chat_catalog_in_postgres":true,"drawing_catalog_in_postgres":true,"chat_workspace_snapshot":true,"chat_exports_all_formats":true,"html_escaped":true,"original_png_bytes":true,"cross_workspace_export_rejected":true,"removed_workspace_retains_history":true,"removed_drawing_workspace_exports_original":true}))
    }.await;
    let restored = async {
        if let Some(id) = thread_id {
            runtime.stardust.workbench_chat()?.delete_thread(&id)?;
        }
        if let Some(id) = job_id {
            runtime.stardust.drawing()?.delete(&id)?;
        }
        let _lock = crate::infra::loader::config::runtime_config_write_lock()
            .lock()
            .await;
        save_runtime_config_vfs(&runtime.vfs_mount, &baseline).await?;
        runtime.publish_runtime_config(baseline);
        Ok::<(), AppError>(())
    }
    .await;
    match (result, restored) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(restore)) => Err(AppError::Other(format!(
            "{error}; restoration failed: {restore}"
        ))),
    }
}
