//! Bounded, database/UI-free counterfactual for the production render event path.
use elaina_core::interface::{
    bus::EventBus,
    renderer::{Bounds, HitRegion},
    AppCommand, CommandKind, EventKind, HitBehavior, ObjectEvent, RenderState,
};

pub fn run() -> i32 {
    let variant = std::env::args()
        .find_map(|a| a.strip_prefix("--variant=").map(str::to_owned))
        .unwrap_or_else(|| "compact".into());
    if !["legacy", "detached", "compact"].contains(&variant.as_str()) {
        return 2;
    }
    let before = crate::memory_release::current_process_memory();
    let (bus, unread) = if variant == "legacy" {
        let (bus, rx) = EventBus::new(1024);
        (bus, Some(rx))
    } else {
        (EventBus::detached(1024), None)
    };
    let mut consumer = bus.subscribe();
    let mut state = RenderState {
        object_id: "renderer.mascot".into(),
        visible: true,
        z_index: 10,
        bounds: Some(Bounds {
            x: 0.0,
            y: 0.0,
            width: 330.0,
            height: 500.0,
        }),
        hit_regions: (0..128)
            .map(|i| HitRegion {
                id: format!("character_{i}"),
                bounds: Bounds {
                    x: i as f64,
                    y: i as f64,
                    width: 12.0,
                    height: 1.0,
                },
                behavior: HitBehavior::Interactive,
                alpha_threshold: None,
                metadata: serde_json::Value::Null,
            })
            .collect(),
        payload: serde_json::Value::Null,
    };
    let command = AppCommand::new(
        "cmd_probe",
        "ui.frontend",
        "window.main",
        CommandKind::WindowClickThroughUpdate,
    );
    let mut payload_bytes = 0;
    for index in 0..1100 {
        state.hit_regions[0].bounds.x = (index % 30) as f64;
        let event = if variant == "compact" {
            crate::commands::window::render_region_updated_event(&command, &state)
        } else {
            ObjectEvent::new(
                "evt_probe",
                "renderer.mascot",
                EventKind::RenderRegionUpdated,
            )
            .with_payload(serde_json::json!({"render_state": state}))
        };
        if index == 0 {
            payload_bytes = serde_json::to_vec(&event).unwrap().len();
        }
        bus.emit_object(event);
        assert!(consumer.try_recv().is_ok());
    }
    let after = crate::memory_release::current_process_memory();
    println!(
        "{}",
        serde_json::json!({
            "passed": true, "variant": variant, "frames": 1100, "regions": 128,
            "event_bytes": payload_bytes, "before": before, "after": after,
            "private_growth_bytes": before.private_bytes.zip(after.private_bytes).map(|(a,b)| b.saturating_sub(a)),
            "scope": "exact executable render-event path; excludes WebView/model/whole-app residency"
        })
    );
    drop(unread);
    0
}
