//! Diagnostic example: plan GPU resources for the real `私服` bundle.
//!
//! This is the autonomously-runnable portion of the Slice 5 real-run: it
//! compiles the real outfit into a bundle and plans the GPU resources (per-page
//! texture plan + ordered sprite draw instances) without creating a surface or
//! presenting pixels. The maintainer runs it to record draw-instance count,
//! batch structure, and per-page texture sizes; the actual visual parity
//! against the current Canvas2D renderer requires observation on real hardware.
//!
//! Run (platform feature required):
//!   cargo run -p elaina-renderer --features platform --example plan_gpu_resources

#[cfg(feature = "platform")]
fn main() {
    use elaina_render_bundle::load_and_compile;
    use elaina_renderer::gpu::plan_resources;
    use std::path::PathBuf;
    use std::time::Instant;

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

    println!("cache_dir: {}", cache_dir.display());
    if !cache_dir.exists() {
        eprintln!("cache dir not found; expects 私服 outfit under Characters/Elaina/Clothing/");
        std::process::exit(2);
    }

    let t0 = Instant::now();
    let bundle = load_and_compile(&cache_dir, serde_json::Value::Null, "Elaina", "私服")
        .expect("compile bundle");
    let compile_us = t0.elapsed().as_micros();

    let t1 = Instant::now();
    let plan = plan_resources(&bundle);
    let plan_us = t1.elapsed().as_micros();

    println!("bundle_compile_us: {compile_us}");
    println!("gpu_plan_us: {plan_us}");
    println!("canvas: {}x{}", plan.canvas_width, plan.canvas_height);
    println!("texture_pages: {}", plan.pages.len());
    println!("draw_instances: {}", plan.instances.len());
    println!(
        "all_premultiplied_alpha: {}",
        plan.pages.iter().all(|p| p.premultiplied_alpha)
    );
    println!("first 3 pages:");
    for p in plan.pages.iter().take(3) {
        println!(
            "  {} {}x{} premul={} ref={}",
            p.page_id, p.width, p.height, p.premultiplied_alpha, p.reference
        );
    }
    println!("first 3 draw instances (back-to-front):");
    for inst in plan.instances.iter().take(3) {
        println!(
            "  xy=({},{}) wh=({},{}) opacity={:.3} blend={} page={}",
            inst.x,
            inst.y,
            inst.width,
            inst.height,
            inst.opacity,
            inst.blend_index,
            inst.page_index
        );
    }
    // Verify back-to-front invariant.
    let mut prev_z = i32::MIN;
    let bundle_z_sorted: Vec<i32> = bundle
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, elaina_render_bundle::NodeKind::Sprite) && n.visible)
        .map(|n| n.z_index)
        .collect();
    for z in &bundle_z_sorted {
        assert!(*z >= prev_z, "z-order not monotonic");
        prev_z = *z;
    }
    println!("z_order_monotonic_back_to_front: true");
    println!(
        "OK: GPU resources planned for {} pages, {} instances.",
        plan.pages.len(),
        plan.instances.len()
    );
}

#[cfg(not(feature = "platform"))]
fn main() {
    eprintln!("this example requires the platform feature: cargo run --features platform --example plan_gpu_resources");
    std::process::exit(2);
}
