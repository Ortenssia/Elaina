//! Renderer-owned global pointer adapter used for local click-through
//! decisions. Wayland deliberately exposes no global pointer position, so the
//! renderer keeps its safe normal-window input behavior there.

use winit::dpi::PhysicalPosition;

use crate::platform::DisplaySession;

pub struct GlobalPointer {
    available: bool,
    #[cfg(target_os = "linux")]
    display: *mut std::ffi::c_void,
}

impl GlobalPointer {
    pub fn new(session: DisplaySession) -> Self {
        #[cfg(target_os = "windows")]
        {
            return Self {
                available: session == DisplaySession::Windows,
            };
        }
        #[cfg(target_os = "linux")]
        {
            let display = if session == DisplaySession::LinuxX11 {
                unsafe { XOpenDisplay(std::ptr::null()) }
            } else {
                std::ptr::null_mut()
            };
            return Self {
                available: !display.is_null(),
                display,
            };
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            let _ = session;
            Self { available: false }
        }
    }

    pub fn is_available(&self) -> bool {
        self.available
    }

    pub fn position(&self) -> Option<PhysicalPosition<i32>> {
        if !self.available {
            return None;
        }
        #[cfg(target_os = "windows")]
        {
            let mut point = Point { x: 0, y: 0 };
            return (unsafe { GetCursorPos(&mut point) } != 0)
                .then_some(PhysicalPosition::new(point.x, point.y));
        }
        #[cfg(target_os = "linux")]
        {
            let root = unsafe { XDefaultRootWindow(self.display) };
            let mut root_return = 0;
            let mut child_return = 0;
            let mut root_x = 0;
            let mut root_y = 0;
            let mut window_x = 0;
            let mut window_y = 0;
            let mut mask = 0;
            let success = unsafe {
                XQueryPointer(
                    self.display,
                    root,
                    &mut root_return,
                    &mut child_return,
                    &mut root_x,
                    &mut root_y,
                    &mut window_x,
                    &mut window_y,
                    &mut mask,
                )
            };
            return (success != 0).then_some(PhysicalPosition::new(root_x, root_y));
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            None
        }
    }

    /// Return the current global left-button state where the platform exposes
    /// it. The native overlay uses this to finish a drag even when click-through
    /// or window movement prevents a local `MouseInput::Released` event.
    pub fn left_button_pressed(&self) -> Option<bool> {
        #[cfg(target_os = "windows")]
        {
            return Some(unsafe { GetAsyncKeyState(VK_LBUTTON) } < 0);
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for GlobalPointer {
    fn drop(&mut self) {
        if !self.display.is_null() {
            unsafe {
                XCloseDisplay(self.display);
            }
            self.display = std::ptr::null_mut();
        }
    }
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn GetCursorPos(point: *mut Point) -> i32;
    fn GetAsyncKeyState(key: i32) -> i16;
}

#[cfg(target_os = "windows")]
const VK_LBUTTON: i32 = 0x01;

#[cfg(target_os = "linux")]
type XWindow = std::ffi::c_ulong;

#[cfg(target_os = "linux")]
#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    fn XCloseDisplay(display: *mut std::ffi::c_void) -> std::ffi::c_int;
    fn XDefaultRootWindow(display: *mut std::ffi::c_void) -> XWindow;
    fn XQueryPointer(
        display: *mut std::ffi::c_void,
        window: XWindow,
        root_return: *mut XWindow,
        child_return: *mut XWindow,
        root_x_return: *mut std::ffi::c_int,
        root_y_return: *mut std::ffi::c_int,
        window_x_return: *mut std::ffi::c_int,
        window_y_return: *mut std::ffi::c_int,
        mask_return: *mut std::ffi::c_uint,
    ) -> std::ffi::c_int;
}
