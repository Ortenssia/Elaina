//! Export immutable authoritative snapshots; the desktop transport owns the
//! native destination dialog and write. Browser callers may explicitly download.
use crate::domain::stardust::workbench::{ChatToolCall, ChatTopic};
use crate::interface::command::AppCommand;
use crate::interface::stardust_export::{
    ChatExportFormat, StardustExportData, MAX_STARDUST_EXPORT_BYTES,
};
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use std::io::Write as IoWrite;

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Request {
    #[serde(rename = "stardust_chat_export")]
    Chat {
        topic_id: String,
        format: ChatExportFormat,
        #[serde(default)]
        expected_revision: Option<u64>,
        #[serde(default)]
        save_as: bool,
    },
    #[serde(rename = "stardust_drawing_export_original")]
    Drawing {
        job_id: String,
        #[serde(default)]
        workspace_id: Option<String>,
        #[serde(default)]
        expected_revision: Option<u64>,
        #[serde(default)]
        save_as: bool,
    },
}
fn too_large() -> AppError {
    AppError::Config("导出内容超过 32 MiB；原始记录保持不变。".into())
}
struct Buffer(Vec<u8>);
impl Buffer {
    fn append(&mut self, value: &str) -> Result<()> {
        self.write_all(value.as_bytes()).map_err(|_| too_large())
    }
    fn html(&mut self, value: &str) -> Result<()> {
        for character in value.chars() {
            match character {
                '&' => self.append("&amp;")?,
                '<' => self.append("&lt;")?,
                '>' => self.append("&gt;")?,
                '"' => self.append("&quot;")?,
                '\'' => self.append("&#39;")?,
                c => {
                    let mut bytes = [0u8; 4];
                    self.append(c.encode_utf8(&mut bytes))?;
                }
            }
        }
        Ok(())
    }
}
impl IoWrite for Buffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self
            .0
            .len()
            .checked_add(bytes.len())
            .is_none_or(|n| n > MAX_STARDUST_EXPORT_BYTES)
        {
            return Err(std::io::Error::other("export size limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn filename(title: &str, extension: &str) -> String {
    let mut safe: String = title
        .chars()
        .take(80)
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    safe = safe.trim().trim_matches('.').to_string();
    if safe.is_empty() {
        safe = "Stardust".into();
    }
    // A prefix also keeps Windows reserved device names from becoming paths.
    format!("Stardust-{safe}.{extension}")
}
/// "web_search · completed" for a call to `capability.web_search`.
fn tool_line(call: &ChatToolCall) -> Result<String> {
    Ok(format!(
        "{} · {}",
        call.name.strip_prefix("capability.").unwrap_or(&call.name),
        serde_json::to_value(call.status)?.as_str().unwrap_or("unknown")
    ))
}
fn chat_bytes(
    topic: &ChatTopic,
    format: ChatExportFormat,
) -> Result<(Vec<u8>, &'static str, &'static str)> {
    let mut output = Buffer(Vec::new());
    match format {
        ChatExportFormat::Json => {
            serde_json::to_writer_pretty(&mut output, &topic.record()).map_err(|e| {
                if e.is_io() {
                    too_large()
                } else {
                    AppError::from(e)
                }
            })?;
            Ok((output.0, "application/json", "json"))
        }
        // Readable exports follow the active path; JSON keeps every branch.
        ChatExportFormat::Markdown => {
            output.append("# ")?;
            output.append(&topic.title)?;
            output.append("\n\n")?;
            for (index, exchange) in topic.active_path().into_iter().enumerate() {
                output.append(&format!("## 用户 {}\n\n", index + 1))?;
                output.append(&exchange.input)?;
                output.append("\n\n")?;
                for response in &exchange.responses {
                    output.append(&format!(
                        "### {} / {} · {}{}\n\n",
                        response.route.provider,
                        response.route.model,
                        serde_json::to_value(response.status)?
                            .as_str()
                            .unwrap_or("unknown"),
                        if exchange.selected_response_id.as_deref() == Some(response.id.as_str()) {
                            " · 已选回复"
                        } else {
                            ""
                        }
                    ))?;
                    for call in &response.tool_calls {
                        output.append(&format!("> 工具：{}\n", tool_line(call)?))?;
                    }
                    if !response.tool_calls.is_empty() {
                        output.append("\n")?;
                    }
                    output.append(&response.text)?;
                    output.append("\n\n")?;
                    if let Some(error) = &response.error {
                        output.append("> 状态信息：")?;
                        output.append(error)?;
                        output.append("\n\n")?;
                    }
                }
            }
            Ok((output.0, "text/markdown;charset=utf-8", "md"))
        }
        ChatExportFormat::Html => {
            output.append("<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"><title>")?;
            output.html(&topic.title)?;
            output.append("</title><style>body{max-width:960px;margin:40px auto;padding:0 24px;font:16px/1.7 system-ui,sans-serif;background:#fafafa;color:#202124}pre{white-space:pre-wrap;overflow-wrap:anywhere;font:inherit;background:#fff;padding:16px;border:1px solid #ddd;border-radius:8px}small{color:#555}</style></head><body><h1>")?;
            output.html(&topic.title)?;
            output.append("</h1>")?;
            for (index, exchange) in topic.active_path().into_iter().enumerate() {
                output.append(&format!("<h2>用户 {}</h2><pre>", index + 1))?;
                output.html(&exchange.input)?;
                output.append("</pre>")?;
                for response in &exchange.responses {
                    output.append("<h3>")?;
                    output.html(&format!(
                        "{} / {}",
                        response.route.provider, response.route.model
                    ))?;
                    output.append("</h3><small>")?;
                    output.html(
                        serde_json::to_value(response.status)?
                            .as_str()
                            .unwrap_or("unknown"),
                    )?;
                    if exchange.selected_response_id.as_deref() == Some(response.id.as_str()) {
                        output.append(" · 已选回复")?;
                    }
                    output.append("</small>")?;
                    for call in &response.tool_calls {
                        output.append("<p><small>工具：")?;
                        output.html(&tool_line(call)?)?;
                        output.append("</small></p>")?;
                    }
                    output.append("<pre>")?;
                    output.html(&response.text)?;
                    output.append("</pre>")?;
                    if let Some(error) = &response.error {
                        output.append("<p>")?;
                        output.html(error)?;
                        output.append("</p>")?;
                    }
                }
            }
            output.append("</body></html>")?;
            Ok((output.0, "text/html;charset=utf-8", "html"))
        }
    }
}
impl super::super::AppRuntime {
    pub(super) fn dispatch_stardust_export_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        if !matches!(
            action,
            "stardust_chat_export" | "stardust_drawing_export_original"
        ) {
            return None;
        }
        Some((|| {
            let request: Request = serde_json::from_value(command.payload.clone())
                .map_err(|e| AppError::Parse(format!("无效的导出参数：{e}")))?;
            let export = match request {
                Request::Chat {
                    topic_id,
                    format,
                    expected_revision,
                    save_as,
                } => {
                    let _native_destination_requested = save_as;
                    let topic = self.stardust.workbench_chat()?.read_topic(&topic_id)?;
                    if expected_revision.is_some_and(|revision| revision != topic.revision) {
                        return Err(AppError::Config("聊天记录已更新，请刷新后再导出。".into()));
                    }
                    let catalog = self.stardust_assistant_catalog()?;
                    let workspace = catalog.find(&topic.assistant_id).or_else(|_| {
                        catalog.find(crate::domain::stardust::workspaces::DEFAULT_CATALOG_ID)
                    })?;
                    let (bytes, mime, extension) = chat_bytes(&topic, format)?;
                    StardustExportData {
                        filename: filename(&topic.title, extension),
                        mime_type: mime.into(),
                        base64: STANDARD.encode(bytes),
                        source_id: topic.id,
                        source_revision: topic.revision,
                        output_directory: workspace.output_directory.clone(),
                    }
                }
                Request::Drawing {
                    job_id,
                    workspace_id,
                    expected_revision,
                    save_as,
                } => {
                    let _native_destination_requested = save_as;
                    let image = self.stardust.drawing()?.read_image(&job_id)?;
                    if expected_revision.is_some_and(|revision| revision != image.job.revision) {
                        return Err(AppError::Config("绘图记录已更新，请刷新后再保存。".into()));
                    }
                    let catalog = self.stardust_drawing_catalog()?;
                    let workspace = catalog.find(&image.job.workspace_id).or_else(|_| {
                        catalog.find(crate::domain::stardust::workspaces::DEFAULT_CATALOG_ID)
                    })?;
                    // A retained job keeps its original owner after that owner's
                    // preferences are removed. Both its immutable owner and the
                    // effective default gallery may request the same artifact.
                    if workspace_id
                        .as_deref()
                        .is_some_and(|id| id != image.job.workspace_id && id != workspace.id)
                    {
                        return Err(AppError::Config("图片不属于选择的绘图工作区。".into()));
                    }
                    let artifact = image
                        .job
                        .artifact
                        .as_ref()
                        .ok_or_else(|| AppError::Config("尚未生成可保存的图片".into()))?;
                    let extension = match artifact.mime_type.as_str() {
                        "image/png" => "png",
                        "image/jpeg" => "jpg",
                        "image/webp" => "webp",
                        _ => return Err(AppError::Config("不支持的图片格式".into())),
                    };
                    StardustExportData {
                        filename: filename(&image.job.id, extension),
                        mime_type: artifact.mime_type.clone(),
                        base64: image.original_base64,
                        source_id: image.job.id,
                        source_revision: image.job.revision,
                        output_directory: workspace.output_directory.clone(),
                    }
                }
            };
            serde_json::to_value(export).map_err(AppError::from)
        })())
    }
}
#[cfg(test)]
mod tests;
