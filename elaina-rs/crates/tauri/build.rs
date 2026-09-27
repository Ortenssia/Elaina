//! The Tauri shell embeds `Web/dist` at compile time, but `cargo build` does
//! not run Tauri's `beforeBuildCommand`. A plain `cargo build -p elaina-tauri`
//! used to embed whatever stale bundle was on disk, so frontend changes
//! silently did not ship. This script rebuilds the bundle when any frontend
//! input is newer than it.
//!
//! Set `ELAINA_SKIP_WEB_BUILD=1` to opt out (a warning is printed if stale).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

/// Inputs whose changes require a new bundle, relative to `Web/`.
const WEB_INPUTS: &[&str] = &[
    "src",
    "public",
    "index.html",
    "package.json",
    "package-lock.json",
    "vite.config.ts",
    "tsconfig.json",
    "tsconfig.node.json",
];

fn main() {
    let web = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"))
        .join("..")
        .join("..")
        .join("Web");
    for input in WEB_INPUTS {
        println!("cargo:rerun-if-changed=../../Web/{input}");
    }
    println!("cargo:rerun-if-changed=../../Web/dist");
    println!("cargo:rerun-if-changed=../../Web/dist/index.html");
    println!("cargo:rerun-if-env-changed=ELAINA_SKIP_WEB_BUILD");
    ensure_frontend_bundle(&web);
    tauri_build::build()
}

fn ensure_frontend_bundle(web: &Path) {
    let built = modified(&web.join("dist").join("index.html"));
    let Some(changed) = WEB_INPUTS
        .iter()
        .filter_map(|input| newest(&web.join(input)))
        .max()
    else {
        return; // No frontend sources (e.g. a packaged source subset).
    };
    if built.is_some_and(|built| built >= changed) {
        return;
    }
    if std::env::var("ELAINA_SKIP_WEB_BUILD").is_ok_and(|value| value == "1") {
        println!(
            "cargo:warning=Web/dist is older than Web sources; this build embeds a stale UI \
             (ELAINA_SKIP_WEB_BUILD=1). Run `npm --prefix Web run build`."
        );
        return;
    }
    if !web.join("node_modules").is_dir() {
        panic!(
            "Web/dist is missing or older than the frontend sources, and Web/node_modules is \
             absent. Run `npm --prefix Web ci` once, then build again."
        );
    }
    // Build scripts run on the host, so `cfg!(windows)` is the host platform.
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let status = Command::new(npm)
        .arg("--prefix")
        .arg(web)
        .args(["run", "build"])
        .status()
        .unwrap_or_else(|error| panic!("Could not start `{npm} run build` for Web/dist: {error}"));
    if !status.success() {
        panic!(
            "`npm --prefix Web run build` failed ({status}); the frontend bundle was not \
             refreshed. Its output is shown above."
        );
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// Newest modification time under `path` (a file or a directory tree).
fn newest(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_dir() {
        return meta.modified().ok();
    }
    std::fs::read_dir(path)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| newest(&entry.path()))
        .chain(meta.modified().ok())
        .max()
}
