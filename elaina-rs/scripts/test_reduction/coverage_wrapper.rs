//! Cargo workspace wrapper: instrument owned crates while reusing dependency builds.
use std::{
    env,
    process::{exit, Command},
};
fn main() {
    let mut args = env::args_os().skip(1);
    let compiler = args.next().expect("Cargo must supply the Rust compiler");
    let args: Vec<_> = args.collect();
    let instrument = args.windows(2).any(|a| {
        a[0] == "--crate-name" && matches!(a[1].to_str(), Some("elaina_core" | "elaina_tauri"))
    });
    let mut command = Command::new(compiler);
    command.args(args);
    if instrument {
        command.args(["-C", "instrument-coverage"]);
    }
    let status = command.status().expect("Could not execute Rust compiler");
    exit(status.code().unwrap_or(1));
}
