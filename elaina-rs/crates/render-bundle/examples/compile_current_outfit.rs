//! Diagnostic example: compile a real PSD/cache-v3 outfit into a render bundle.
//!
//! This is the autonomously-runnable portion of the Slice 3 real-run: it proves
//! the compiler produces a deterministic, validated bundle from the actual
//! Elaina source assets without requiring a GPU window. The maintainer runs it
//! against the exact current release source to record source-to-bundle
//! determinism, node count, texture count, source compile time, runtime load
//! time, bundle size, and resolved relative resources.
//!
//! Path policy: the cache directory is resolved from the cargo manifest
//! directory (this is a developer diagnostic, not production code, so
//! `CARGO_MANIFEST_DIR` is acceptable here). Production code resolves the same
//! path through the runtime's portable path helpers, never `CARGO_MANIFEST_DIR`.
//!
//! Run:
//!   cargo run -p elaina-render-bundle --example compile_current_outfit

use std::path::PathBuf;
use std::time::Instant;

use elaina_render_bundle::{load_and_compile, serialize_bundle};

fn main() {
    // Resolve the cache dir from the crate manifest (developer diagnostic).
    // crates/render-bundle -> elaina-rs -> <repo-root>. Three ancestors up.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .ancestors()
        .nth(2)
        .expect("manifest is under <repo>/elaina-rs/crates/render-bundle")
        .to_path_buf();
    // The repo root is the parent of elaina-rs.
    let repo_root = repo_root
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
        eprintln!(
            "cache dir not found; this example expects the 私服 outfit under Characters/Elaina/Clothing/"
        );
        std::process::exit(2);
    }

    let t0 = Instant::now();
    let bundle = match load_and_compile(&cache_dir, serde_json::Value::Null, "Elaina", "私服") {
        Ok(b) => b,
        Err(e) => {
            eprintln!("compile failed: {e}");
            std::process::exit(1);
        }
    };
    let compile_us = t0.elapsed().as_micros();

    let json = serialize_bundle(&bundle).expect("serialize");
    let bundle_size = json.len();

    println!(
        "schema_version: {}.{}",
        bundle.manifest.schema_version.major, bundle.manifest.schema_version.minor
    );
    println!(
        "source_content_hash: {}",
        bundle.manifest.source_content_hash
    );
    println!(
        "canvas: {}x{}",
        bundle.manifest.canvas_width, bundle.manifest.canvas_height
    );
    println!("texture_atlas_pages: {}", bundle.texture_atlas_pages.len());
    println!("nodes: {}", bundle.nodes.len());
    println!("hit_masks: {}", bundle.hit_masks.len());
    println!("parameters: {}", bundle.parameters.len());
    println!("optional_expression: {}", bundle.optional_expression.len());
    println!("source_compile_time_us: {compile_us}");
    println!("bundle_json_size_bytes: {bundle_size}");
    println!("first 3 texture references:");
    for page in bundle.texture_atlas_pages.iter().take(3) {
        println!(
            "  page_id={} reference={} {}x{}",
            page.page_id, page.reference, page.width, page.height
        );
    }
    println!("first 3 nodes:");
    for node in bundle.nodes.iter().take(3) {
        println!(
            "  id={} kind={:?} z={} visible={} opacity={:.3} blend={:?} -> page {}",
            node.id,
            node.kind,
            node.z_index,
            node.visible,
            node.opacity,
            node.blend_mode,
            node.layer.page_id
        );
    }
    println!("OK: bundle compiled and validated.");
}
