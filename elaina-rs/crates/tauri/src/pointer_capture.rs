/// Frontend hit regions use WebView CSS pixels, not the monitor's logical pixels.
pub(crate) fn css_pointer(
    screen: (i32, i32),
    client_origin: (i32, i32),
    ratio: f64,
) -> elaina_core::interface::renderer::Point {
    elaina_core::interface::renderer::Point {
        x: f64::from(screen.0 - client_origin.0) / ratio,
        y: f64::from(screen.1 - client_origin.1) / ratio,
    }
}

/// Keep a gesture that began on an interactive pixel alive across transparent space.
/// Pressing on another application's blank desktop must not admit a new gesture.
#[derive(Default)]
pub(crate) struct PointerCaptureLatch {
    was_down: bool,
    held: bool,
}

impl PointerCaptureLatch {
    pub(crate) fn update(&mut self, hit: bool, primary_down: Option<bool>) -> bool {
        let down = primary_down.unwrap_or(false);
        if !down {
            self.held = false;
        } else if !self.was_down {
            self.held = hit;
        }
        self.was_down = down;
        hit || self.held
    }
}

#[cfg(windows)]
pub(crate) fn primary_button_down() -> Option<bool> {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    // SM_SWAPBUTTON supports users whose primary button is the right button.
    let primary = if unsafe { GetSystemMetrics(23) } != 0 {
        2
    } else {
        1
    };
    Some(unsafe { GetAsyncKeyState(primary) } < 0)
}

#[cfg(not(windows))]
pub(crate) fn primary_button_down() -> Option<bool> {
    // The existing compositor path is retained where global button state is unavailable.
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_dpi_pointer_uses_css_ratio_and_client_origin() {
        // Monitor scale is 2.0, WebView stays at 1.5, client starts on the left display.
        let point = css_pointer((1940, 150), (-2560, 0), 1.5);
        assert_eq!((point.x, point.y), (3000.0, 100.0));
        let point = css_pointer((150, 165), (0, 15), 1.5);
        assert_eq!((point.x, point.y), (100.0, 100.0));
    }

    #[test]
    fn admitted_drag_survives_holes_and_releases_immediately() {
        let mut latch = PointerCaptureLatch::default();
        assert!(latch.update(true, Some(false)));
        assert!(latch.update(true, Some(true)));
        assert!(latch.update(false, Some(true)));
        assert!(!latch.update(false, Some(false)));
    }

    #[test]
    fn press_outside_does_not_capture_when_crossing_character() {
        let mut latch = PointerCaptureLatch::default();
        assert!(!latch.update(false, Some(true)));
        assert!(latch.update(true, Some(true)));
        assert!(!latch.update(false, Some(true)));
        assert!(!latch.update(false, None));
        assert!(latch.update(true, None));
        assert!(!latch.update(false, None));
    }
}
