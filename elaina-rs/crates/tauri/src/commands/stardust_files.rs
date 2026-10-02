//! Native destinations for authorized, authoritative Stardust exports.
//! The renderer supplies source identities, never writable paths or file bytes.
use base64::{engine::general_purpose::STANDARD, Engine};
use elaina_core::interface::{
    stardust_export::{StardustExportData, MAX_STARDUST_EXPORT_BYTES},
    AppCommand, CommandKind, CommandResult, OperationStatus, ProtocolError, ProtocolErrorKind,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn settings_action<'a>(command: &'a AppCommand) -> Option<&'a str> {
    (command.target == "runtime.elaina" && matches!(command.kind, CommandKind::SettingsWrite))
        .then(|| command.payload.get("action").and_then(Value::as_str))
        .flatten()
}

fn failed(command: &AppCommand, message: impl Into<String>) -> CommandResult {
    CommandResult::failed(
        command,
        ProtocolError::new(
            ProtocolErrorKind::BadRequest,
            "stardust.native_file_failed",
            message,
        ),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectoryRequest {
    action: String,
    #[serde(default)]
    initial_directory: Option<String>,
}

/// Call only after the runtime has authorized and audited this command.
pub async fn dispatch_directory_command(
    app: &tauri::AppHandle,
    command: &AppCommand,
) -> Option<CommandResult> {
    if settings_action(command) != Some("stardust_choose_output_directory") {
        return None;
    }
    let result = async {
        let request: DirectoryRequest = serde_json::from_value(command.payload.clone())
            .map_err(|error| format!("文件夹选择请求无效：{error}"))?;
        if request.action != "stardust_choose_output_directory" {
            return Err("文件夹选择操作无效".to_string());
        }
        let initial = validate_directory(request.initial_directory.as_deref())?;
        #[cfg(windows)]
        {
            let owner = native_owner(app);
            let selected =
                run_sta(move || windows_dialog::choose_directory(owner, initial)).await?;
            match selected {
                Some(path) => Ok(json!({"status": "selected", "path": path_text(&path)?})),
                None => Ok(json!({"status": "cancelled"})),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (app, initial);
            Ok(json!({"status": "unsupported"}))
        }
    }
    .await;
    Some(match result {
        Ok(payload) => CommandResult::finished(command, payload),
        Err(error) => failed(command, error),
    })
}

/// Replace only a finished Core export, preserving failed/non-export results.
pub async fn complete_export(
    app: &tauri::AppHandle,
    command: &AppCommand,
    mut result: CommandResult,
) -> CommandResult {
    if !matches!(
        settings_action(command),
        Some("stardust_chat_export" | "stardust_drawing_export_original")
    ) || command.payload.get("save_as").and_then(Value::as_bool) != Some(true)
        || !result.ok
        || !matches!(result.status, OperationStatus::Finished)
    {
        return result;
    }
    let payload = std::mem::take(&mut result.payload);
    let verified = match verify_export(command, payload) {
        Ok(verified) => verified,
        Err(error) => return failed(command, error),
    };
    #[cfg(windows)]
    {
        let owner = native_owner(app);
        match run_sta(move || {
            let selected = windows_dialog::choose_save(owner, &verified)?;
            finish_save(selected, &verified)
        })
        .await
        {
            Ok(payload) => result.payload = payload,
            Err(error) => return failed(command, error),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        result.payload = json!({"status": "unsupported", "data": verified.data});
    }
    result
}

struct VerifiedExport {
    data: StardustExportData,
    bytes: Vec<u8>,
    extension: &'static str,
    initial_directory: Option<PathBuf>,
}

fn verify_export(command: &AppCommand, payload: Value) -> Result<VerifiedExport, String> {
    let data: StardustExportData =
        serde_json::from_value(payload).map_err(|error| format!("导出响应无效：{error}"))?;
    let source_key = match settings_action(command) {
        Some("stardust_chat_export") => "thread_id",
        Some("stardust_drawing_export_original") => "job_id",
        _ => return Err("导出操作无效".into()),
    };
    if command.payload.get(source_key).and_then(Value::as_str) != Some(data.source_id.as_str())
        || data.source_id.is_empty()
        || data.source_revision == 0
    {
        return Err("导出来源与所选记录不一致".into());
    }
    if let Some(expected) = command.payload.get("expected_revision") {
        if expected.as_u64() != Some(data.source_revision) {
            return Err("导出版本与所选记录不一致，请重新读取后重试".into());
        }
    }
    let extension = mime_extension(&data.mime_type)?;
    validate_filename(&data.filename, extension)?;
    let initial_directory = validate_directory(data.output_directory.as_deref())?;
    let maximum_encoded = 4 * MAX_STARDUST_EXPORT_BYTES.div_ceil(3);
    if data.base64.len() > maximum_encoded {
        return Err("导出内容超过 32 MiB".into());
    }
    let bytes = STANDARD
        .decode(&data.base64)
        .map_err(|_| "导出字节编码无效".to_string())?;
    if bytes.len() > MAX_STARDUST_EXPORT_BYTES || STANDARD.encode(&bytes) != data.base64 {
        return Err("导出内容大小或编码无效".into());
    }
    Ok(VerifiedExport {
        data,
        bytes,
        extension,
        initial_directory,
    })
}

fn mime_extension(mime: &str) -> Result<&'static str, String> {
    match mime {
        "text/markdown;charset=utf-8" => Ok("md"),
        "application/json" => Ok("json"),
        "text/html;charset=utf-8" => Ok("html"),
        "image/png" => Ok("png"),
        "image/jpeg" => Ok("jpg"),
        "image/webp" => Ok("webp"),
        _ => Err("导出文件类型不受支持".into()),
    }
}

fn validate_filename(filename: &str, extension: &str) -> Result<(), String> {
    let stem = filename
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
            })
        });
    let actual_extension = Path::new(filename)
        .extension()
        .and_then(|value| value.to_str());
    if filename.is_empty()
        || filename.encode_utf16().count() > 255
        || filename != filename.trim()
        || filename.ends_with('.')
        || filename
            .chars()
            .any(|value| value.is_control() || "<>:\"/\\|?*".contains(value))
        || reserved
        || !actual_extension.is_some_and(|value| {
            value.eq_ignore_ascii_case(extension)
                || (extension == "jpg" && value.eq_ignore_ascii_case("jpeg"))
        })
    {
        return Err("导出文件名或扩展名无效".into());
    }
    Ok(())
}

fn validate_directory(value: Option<&str>) -> Result<Option<PathBuf>, String> {
    value
        .map(|value| {
            let path = PathBuf::from(value);
            if value.is_empty()
                || value.len() > 4096
                || value.chars().any(char::is_control)
                || !path.is_absolute()
            {
                return Err("保存目录必须是有效的绝对路径".into());
            }
            Ok(path)
        })
        .transpose()
}

#[cfg(any(windows, test))]
fn path_text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "所选文件路径无法表示为 Unicode 文本".into())
}

#[cfg(any(windows, test))]
fn finish_save(selected: Option<PathBuf>, export: &VerifiedExport) -> Result<Value, String> {
    let Some(path) = selected else {
        return Ok(json!({"status": "cancelled", "filename": export.data.filename}));
    };
    let path_string = path_text(&path)?;
    let filename = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or("所选文件名无效")?;
    validate_filename(filename, export.extension)?;
    write_atomic(&path, &export.bytes)?;
    Ok(json!({"status": "saved", "filename": filename, "path": path_string}))
}

/// Write first, then replace: failure never truncates an existing destination.
#[cfg(any(windows, test))]
fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    if bytes.len() > MAX_STARDUST_EXPORT_BYTES || !target.is_absolute() {
        return Err("导出目标或内容大小无效".into());
    }
    let parent = target
        .parent()
        .filter(|path| path.is_dir())
        .ok_or("保存目录不存在")?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| format!("无法创建临时文件：{error}"))?
        .as_nanos();
    let mut temporary = None;
    for _ in 0..32 {
        let path = parent.join(format!(
            ".stardust-export-{}-{stamp}-{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => {
                temporary = Some((TemporaryFile(path), file));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("无法创建保存文件：{error}")),
        }
    }
    let (temporary, mut file) = temporary.ok_or("无法创建唯一临时文件")?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|error| format!("写入文件失败：{error}"))?;
    drop(file);
    replace_file(&temporary.0, target)?;
    Ok(())
}

#[cfg(any(windows, test))]
struct TemporaryFile(PathBuf);
#[cfg(any(windows, test))]
impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(windows)]
fn replace_file(source: &Path, target: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::PCWSTR,
        Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        },
    };
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        MoveFileExW(
            PCWSTR(source.as_ptr()),
            PCWSTR(target.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(|error| format!("保存文件失败；已有文件保持不变：{error}"))
}

#[cfg(all(not(windows), test))]
fn replace_file(source: &Path, target: &Path) -> Result<(), String> {
    std::fs::rename(source, target).map_err(|error| format!("保存文件失败：{error}"))
}

#[cfg(any(windows, test))]
fn dialog_was_cancelled(code: i32) -> bool {
    code as u32 == 0x8007_04C7
}

#[cfg(windows)]
fn native_owner(app: &tauri::AppHandle) -> usize {
    use tauri::Manager;
    app.get_webview_window("platform")
        .or_else(|| app.get_webview_window("main"))
        .and_then(|window| window.hwnd().ok())
        .map(|window| window.0 as usize)
        .unwrap_or(0)
}

#[cfg(any(windows, test))]
struct ChooserLease;
#[cfg(any(windows, test))]
static CHOOSER_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(any(windows, test))]
impl ChooserLease {
    fn acquire() -> Result<Self, String> {
        use std::sync::atomic::Ordering;
        CHOOSER_BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| "另一个保存或目录选择窗口仍在打开，请完成后重试".into())
    }
}
#[cfg(any(windows, test))]
impl Drop for ChooserLease {
    fn drop(&mut self) {
        CHOOSER_BUSY.store(false, std::sync::atomic::Ordering::Release);
    }
}

#[cfg(windows)]
async fn run_sta<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let lease = ChooserLease::acquire()?;
    let (send, receive) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("stardust-file-dialog".into())
        .spawn(move || {
            let _lease = lease;
            let outcome = windows_dialog::with_apartment(operation);
            let _ = send.send(outcome);
        })
        .map_err(|error| format!("无法打开系统选择窗口：{error}"))?;
    receive
        .await
        .map_err(|error| format!("系统选择窗口异常结束：{error}"))?
}

#[cfg(windows)]
mod windows_dialog {
    use super::*;
    use windows::{
        core::{PCWSTR, PWSTR},
        Win32::{
            Foundation::HWND,
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            },
            UI::Shell::{
                Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog,
                IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName,
                FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
                FOS_PICKFOLDERS, FOS_STRICTFILETYPES, SIGDN_FILESYSPATH,
            },
        },
    };

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    pub(super) fn with_apartment<T>(
        operation: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }
            .map_err(|error| format!("无法初始化系统选择窗口：{error}"))?;
        let _apartment = Apartment;
        operation()
    }

    struct ShellPath(PWSTR);
    impl Drop for ShellPath {
        fn drop(&mut self) {
            unsafe {
                CoTaskMemFree(Some(self.0 .0.cast()));
            }
        }
    }
    fn selected_path(dialog: &IFileDialog) -> Result<PathBuf, String> {
        let item =
            unsafe { dialog.GetResult() }.map_err(|error| format!("无法读取所选文件：{error}"))?;
        let text = ShellPath(
            unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }
                .map_err(|error| format!("所选位置不是文件系统路径：{error}"))?,
        );
        let path = PathBuf::from(
            unsafe { text.0.to_string() }.map_err(|error| format!("所选路径无效：{error}"))?,
        );
        if !path.is_absolute() {
            return Err("所选位置不是绝对路径".into());
        }
        Ok(path)
    }
    fn set_initial(dialog: &IFileDialog, initial: Option<&Path>) -> Result<(), String> {
        if let Some(path) = initial {
            if !path.is_dir() {
                return Err("配置的保存目录不存在，请修改后重试".into());
            }
            let text = wide(path_text(path)?);
            let item: IShellItem =
                unsafe { SHCreateItemFromParsingName(PCWSTR(text.as_ptr()), None) }
                    .map_err(|error| format!("无法打开配置的保存目录：{error}"))?;
            unsafe { dialog.SetDefaultFolder(&item) }
                .map_err(|error| format!("无法设置保存目录：{error}"))?;
        }
        Ok(())
    }
    fn show(dialog: &IFileDialog, owner: usize) -> Result<bool, String> {
        match unsafe { dialog.Show((owner != 0).then_some(HWND(owner as *mut _))) } {
            Ok(()) => Ok(true),
            Err(error) if dialog_was_cancelled(error.code().0) => Ok(false),
            Err(error) => Err(format!("系统选择窗口失败：{error}")),
        }
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    pub(super) fn choose_directory(
        owner: usize,
        initial: Option<PathBuf>,
    ) -> Result<Option<PathBuf>, String> {
        let dialog: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }
                .map_err(|error| format!("无法打开文件夹选择窗口：{error}"))?;
        unsafe {
            dialog.SetOptions(
                dialog.GetOptions().map_err(|error| error.to_string())?
                    | FOS_PICKFOLDERS
                    | FOS_FORCEFILESYSTEM
                    | FOS_NOCHANGEDIR
                    | FOS_PATHMUSTEXIST,
            )
        }
        .map_err(|error| format!("无法配置文件夹选择窗口：{error}"))?;
        let title = wide("选择 Stardust 保存目录");
        unsafe { dialog.SetTitle(PCWSTR(title.as_ptr())) }.map_err(|error| error.to_string())?;
        set_initial(&dialog, initial.as_deref())?;
        if !show(&dialog, owner)? {
            return Ok(None);
        }
        let path = selected_path(&dialog)?;
        if !path.is_dir() {
            return Err("所选位置不是文件夹".into());
        }
        Ok(Some(path))
    }

    pub(super) fn choose_save(
        owner: usize,
        export: &VerifiedExport,
    ) -> Result<Option<PathBuf>, String> {
        let dialog: IFileSaveDialog =
            unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) }
                .map_err(|error| format!("无法打开保存窗口：{error}"))?;
        unsafe {
            dialog.SetOptions(
                dialog.GetOptions().map_err(|error| error.to_string())?
                    | FOS_FORCEFILESYSTEM
                    | FOS_NOCHANGEDIR
                    | FOS_PATHMUSTEXIST
                    | FOS_OVERWRITEPROMPT
                    | FOS_STRICTFILETYPES,
            )
        }
        .map_err(|error| format!("无法配置保存窗口：{error}"))?;
        let title = wide("保存 Stardust 文件");
        let filename = wide(&export.data.filename);
        let extension = wide(export.extension);
        let filter_name = wide(&format!(
            "Stardust {} 文件",
            export.extension.to_uppercase()
        ));
        let pattern_text = if export.extension == "jpg" {
            "*.jpg;*.jpeg".to_string()
        } else {
            format!("*.{}", export.extension)
        };
        let pattern = wide(&pattern_text);
        unsafe {
            dialog
                .SetTitle(PCWSTR(title.as_ptr()))
                .map_err(|error| error.to_string())?;
            dialog
                .SetFileName(PCWSTR(filename.as_ptr()))
                .map_err(|error| error.to_string())?;
            dialog
                .SetDefaultExtension(PCWSTR(extension.as_ptr()))
                .map_err(|error| error.to_string())?;
            dialog
                .SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: PCWSTR(filter_name.as_ptr()),
                    pszSpec: PCWSTR(pattern.as_ptr()),
                }])
                .map_err(|error| error.to_string())?;
        }
        set_initial(&dialog, export.initial_directory.as_deref())?;
        if !show(&dialog, owner)? {
            return Ok(None);
        }
        Ok(Some(selected_path(&dialog)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn command() -> AppCommand {
        let mut command = AppCommand::new(
            "export-test",
            "ui.frontend",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        );
        command.payload = json!({"action":"stardust_drawing_export_original","job_id":"drawing.1","expected_revision":3,"save_as":true});
        command
    }
    fn export(bytes: &[u8]) -> StardustExportData {
        StardustExportData {
            filename: "Stardust-original.png".into(),
            mime_type: "image/png".into(),
            base64: STANDARD.encode(bytes),
            source_id: "drawing.1".into(),
            source_revision: 3,
            output_directory: None,
        }
    }
    fn temporary_directory() -> PathBuf {
        let path = std::env::temp_dir().join(elaina_core::interface::new_protocol_id(
            "stardust_native_writer",
        ));
        std::fs::create_dir(&path).unwrap();
        path
    }
    #[test]
    fn original_bytes_and_overwrite_are_written_exactly() {
        let root = temporary_directory();
        let target = root.join("original.png");
        let bytes = b"\x89PNG\r\n\x1a\n\x00\xfforiginal bytes";
        let verified =
            verify_export(&command(), serde_json::to_value(export(bytes)).unwrap()).unwrap();
        let saved = finish_save(Some(target.clone()), &verified).unwrap();
        assert_eq!(saved["status"], "saved");
        assert_eq!(std::fs::read(&target).unwrap(), bytes);
        let replacement = b"exact replacement\x00\xff";
        write_atomic(&target, replacement).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), replacement);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_publish_retains_existing_destination_and_removes_temp() {
        let root = temporary_directory();
        let target = root.join("folder.png");
        std::fs::create_dir(&target).unwrap();
        let existing = target.join("keep.txt");
        std::fs::write(&existing, b"original").unwrap();
        assert!(write_atomic(&target, b"replacement").is_err());
        assert_eq!(std::fs::read(&existing).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        assert!(write_atomic(&root.join("missing").join("file.png"), b"bytes").is_err());
        assert_eq!(std::fs::read(&existing).unwrap(), b"original");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[cfg(windows)]
    #[test]
    fn locked_destination_retains_original_bytes_after_failed_replace() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = temporary_directory();
        let target = root.join("locked.png");
        std::fs::write(&target, b"existing original bytes").unwrap();
        let locked = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)
            .unwrap();
        assert!(write_atomic(&target, b"replacement bytes").is_err());
        drop(locked);
        assert_eq!(std::fs::read(&target).unwrap(), b"existing original bytes");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn cancelled_selection_creates_no_file() {
        let root = temporary_directory();
        let mut data = export(b"bytes");
        data.output_directory = Some(root.to_str().unwrap().into());
        let verified = verify_export(&command(), serde_json::to_value(data).unwrap()).unwrap();
        assert_eq!(finish_save(None, &verified).unwrap()["status"], "cancelled");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        assert!(dialog_was_cancelled(0x8007_04C7u32 as i32));
        assert!(!dialog_was_cancelled(0x8007_0005u32 as i32));
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn export_binding_and_canonical_bytes_are_checked() {
        let mut data = export(b"owned bytes");
        data.source_id = "other".into();
        assert!(verify_export(&command(), serde_json::to_value(&data).unwrap()).is_err());
        data.source_id = "drawing.1".into();
        data.source_revision = 4;
        assert!(verify_export(&command(), serde_json::to_value(&data).unwrap()).is_err());
        data.source_revision = 3;
        data.filename = "../escape.png".into();
        assert!(verify_export(&command(), serde_json::to_value(&data).unwrap()).is_err());
        data.filename = "Stardust-original.json".into();
        assert!(verify_export(&command(), serde_json::to_value(&data).unwrap()).is_err());
        data.filename = "Stardust-original.png".into();
        data.base64.push('\n');
        assert!(verify_export(&command(), serde_json::to_value(&data).unwrap()).is_err());
        assert!(validate_filename("CON.png", "png").is_err());
        assert!(validate_filename("safe.jpeg", "jpg").is_ok());
    }
    #[test]
    fn destination_extension_is_checked_before_writing() {
        let root = temporary_directory();
        let verified =
            verify_export(&command(), serde_json::to_value(export(b"bytes")).unwrap()).unwrap();
        assert!(finish_save(Some(root.join("incorrect.json")), &verified).is_err());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn directory_request_cannot_supply_bytes_or_destination_file() {
        assert!(serde_json::from_value::<DirectoryRequest>(
            json!({"action":"stardust_choose_output_directory","base64":"AAAA"})
        )
        .is_err());
        assert!(serde_json::from_value::<DirectoryRequest>(
            json!({"action":"stardust_choose_output_directory","path":"C:/overwrite.txt"})
        )
        .is_err());
        assert!(validate_directory(Some("relative/directory")).is_err());
    }
    #[test]
    fn chooser_lease_is_exclusive_and_released() {
        let lease = ChooserLease::acquire().unwrap();
        assert!(ChooserLease::acquire().is_err());
        drop(lease);
        let second = ChooserLease::acquire().unwrap();
        drop(second);
    }
}
