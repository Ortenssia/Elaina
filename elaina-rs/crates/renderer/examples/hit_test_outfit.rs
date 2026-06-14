//! Diagnostic example: run the hit tester against the real `私服` bundle.
//!
//! Compiles the real outfit, builds a hit tester, and samples a few canvas
//! points to prove z-aware hit testing and semantic-zone resolution work
//! against real source assets without a GPU window. The maintainer runs it to
//! record hit-test coverage; the actual click-through / input-region behavior
//! on Windows/X11/Wayland is observed per the Slice 6 acceptance matrix.
//!
//! Run:
//!   cargo run -p elaina-renderer --example hit_test_outfit

use std::path::PathBuf;

use elaina_render_bundle::load_and_compile;
use elaina_renderer::input::{CanvasPoint, HitTester};

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let elaina_rs = manifest_dir
        .ancestors()
        .nth(2)
        .expect("manifest under <repo>/elaina-rs/crates/renderer");
    let repo_root = elaina_rs
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let cache_dir = repo_root
        .join("Characters")
        .join("Elaina")
        .join("Clothing")
        .join("私服")
        .join("私服_cache_v3");

    if !cache_dir.exists() {
        eprintln!("cache dir not found; expects 私服 outfit under Characters/Elaina/Clothing/");
        std::process::exit(2);
    }

    let bundle = load_and_compile(&cache_dir, serde_json::Value::Null, "Elaina", "私服")
        .expect("compile bundle");
    let tester = HitTester::from_bundle(&bundle);

    println!("hittable_nodes: {}", tester.hit_count());
    println!("masks: {}", tester.mask_count());

    // Sample the canvas center and a few derived points.
    let cx = bundle.manifest.canvas_width as f32 / 2.0;
    let cy = bundle.manifest.canvas_height as f32 / 2.0;
    for (label, p) in [
        ("center", CanvasPoint { x: cx, y: cy }),
        ("upper_third", CanvasPoint { x: cx, y: cy * 0.4 }),
        ("off_canvas", CanvasPoint { x: -50.0, y: -50.0 }),
    ] {
        match tester.hit_test(p) {
            Some(hit) => println!(
                "{label}: HIT node={} zone={}",
                hit.node_id,
                hit.zone.as_deref().unwrap_or("<none>")
            ),
            None => println!("{label}: miss"),
        }
    }
    println!("OK: hit tester built and sampled against real bundle.");
}
