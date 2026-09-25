//! Own the actual Python worker, including Windows venv redirector descendants.
use crate::Result;

#[cfg(windows)]
pub struct ExportProcess(windows_sys::Win32::Foundation::HANDLE);
#[cfg(not(windows))]
pub struct ExportProcess;

// The uniquely owned kernel handle may move with its Tokio task; it is never shared.
#[cfg(windows)]
unsafe impl Send for ExportProcess {}

impl ExportProcess {
    pub fn new(command: &mut tokio::process::Command, id: &str) -> Result<Self> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::*;
            let name = format!("Local\\ElainaWeightExport-{id}");
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            // A non-inheritable controlling handle lives only in this task.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), wide.as_ptr()) };
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            let job = Self(handle);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const _,
                    std::mem::size_of_val(&limits) as u32,
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
            command.env("ELAINA_EXPORT_JOB", name);
            Ok(job)
        }
        #[cfg(not(windows))]
        {
            let _ = (command, id);
            Ok(Self)
        }
    }
    pub fn stop(&mut self) {
        #[cfg(windows)]
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}
impl Drop for ExportProcess {
    fn drop(&mut self) {
        self.stop();
    }
}
