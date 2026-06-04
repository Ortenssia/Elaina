# WebKitGTK QA Compatibility Checklist

This checklist documents key rendering, multimedia, and windowing behavior differences between WebView2 (Windows) and WebKitGTK (Linux) for Elaina.

## 1. Transparency & Compositing
- **WebKitGTK (X11)**: Transparency is supported but requires an active compositing manager (e.g., picom on i3/Xmonad, or built-in X11 compositors). Without compositing, transparent areas render black.
- **WebKitGTK (Wayland)**: Standard Tauri transparency is active, but input click-through is not natively supported via `set_ignore_cursor_events` in standard Wayland windowing. The system degrades to a framed `normal_window` to avoid mouse lockouts.

## 2. CSS & Layout Details
- **Backdrop-Filter**: `backdrop-filter` (e.g., blurred overlays) is unreliable or completely ignored in WebKitGTK unless hardware acceleration is enabled and supported by the GPU driver. Avoid overlay paths that rely strictly on blur for readability; fallback to solid translucent backgrounds.
- **Scrollbars**: Custom scrollbar styles (`::-webkit-scrollbar`) are supported but may render slightly differently depending on the GTK theme. Prefer standard CSS overflow properties.

## 3. Media & Autoplay
- **Autoplay Policy**: WebKitGTK defaults to a strict audio autoplay block without prior user interaction. The Tauri startup config uses the `--autoplay-policy=no-user-gesture-required` additional browser arg to bypass this, but manual checks should verify character voice playback.
- **Formats**: Ensure audio files are compiled in widely supported formats (like `.wav` or `.ogg`). WebKitGTK uses GStreamer underneath; make sure `gstreamer` plugins (`bad`/`ugly`/`good`) are installed.
