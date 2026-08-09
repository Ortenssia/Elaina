use std::sync::Arc;
use tokio::sync::broadcast;

use super::bus_mirror::*;
use super::event::ObjectEvent;
use super::event_types::AppEvent;
use super::new_protocol_id;

#[derive(Clone)]
pub struct EventBus {
    tx: Arc<broadcast::Sender<AppEvent>>,
    context: Option<Arc<EventContext>>,
}

#[derive(Clone, Debug)]
pub struct EventContext {
    pub source: String,
    pub target: Option<String>,
    pub correlation_id: Option<String>,
    pub causation_id: Option<String>,
    pub session_id: Option<String>,
    pub surface_mode: Option<String>,
}

impl EventBus {
    pub fn new(capacity: usize) -> (Self, broadcast::Receiver<AppEvent>) {
        let (tx, rx) = broadcast::channel(capacity);
        (
            EventBus {
                tx: Arc::new(tx),
                context: None,
            },
            rx,
        )
    }

    pub fn with_context(
        &self,
        source: impl Into<String>,
        target: Option<String>,
        correlation_id: Option<String>,
        causation_id: Option<String>,
    ) -> Self {
        Self {
            tx: self.tx.clone(),
            context: Some(Arc::new(EventContext {
                source: source.into(),
                target,
                correlation_id,
                causation_id,
                session_id: None,
                surface_mode: None,
            })),
        }
    }

    pub fn with_dialogue_context(
        &self,
        source: impl Into<String>,
        target: Option<String>,
        correlation_id: Option<String>,
        causation_id: Option<String>,
        session_id: impl Into<String>,
        surface_mode: impl Into<String>,
    ) -> Self {
        Self {
            tx: self.tx.clone(),
            context: Some(Arc::new(EventContext {
                source: source.into(),
                target,
                correlation_id,
                causation_id,
                session_id: Some(session_id.into()),
                surface_mode: Some(surface_mode.into()),
            })),
        }
    }

    pub fn emit(&self, event: AppEvent) {
        let mirrored = self.mirror_legacy_event(&event);
        let _ = self.tx.send(event);
        if let Some(object_event) = mirrored {
            let _ = self.tx.send(AppEvent::Object(object_event));
        }
    }

    pub fn emit_object(&self, event: ObjectEvent) {
        let _ = self.tx.send(AppEvent::Object(event));
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.tx.subscribe()
    }

    pub fn correlation_id(&self) -> Option<String> {
        self.context.as_ref().and_then(|c| c.correlation_id.clone())
    }

    pub fn causation_id(&self) -> Option<String> {
        self.context.as_ref().and_then(|c| c.causation_id.clone())
    }

    fn mirror_legacy_event(&self, event: &AppEvent) -> Option<ObjectEvent> {
        let (default_source, kind, status, mut payload, error) = match event {
            AppEvent::Dialogue(dialogue) => mirror_dialogue_event(dialogue),
            AppEvent::Multimodal(multimodal) => mirror_multimodal_event(multimodal),
            AppEvent::Ui(ui) => mirror_ui_event(ui),
            AppEvent::Semantic(_) | AppEvent::Object(_) => return None,
        };

        let source = self
            .context
            .as_ref()
            .map(|context| context.source.as_str())
            .unwrap_or(default_source);
        if let Some(context) = &self.context {
            if let Some(session_id) = &context.session_id {
                payload["session_id"] = serde_json::json!(session_id);
            }
            if let Some(surface_mode) = &context.surface_mode {
                payload["surface_mode"] = serde_json::json!(surface_mode);
            }
        }
        let mut object_event = ObjectEvent::new(new_protocol_id("evt"), source, kind)
            .with_status(status)
            .with_payload(payload);

        if let Some(context) = &self.context {
            if let Some(target) = &context.target {
                object_event = object_event.with_target(target.clone());
            }
            if let Some(correlation_id) = &context.correlation_id {
                object_event = object_event.with_correlation(correlation_id.clone());
            }
            if let Some(causation_id) = &context.causation_id {
                object_event = object_event.with_causation(causation_id.clone());
            }
        } else {
            object_event = object_event.with_target("ui.frontend");
        }

        if let Some(error) = error {
            object_event = object_event.with_error(error);
        }

        Some(object_event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::event_types::{DialogueEvent, UiEvent};

    #[tokio::test]
    async fn test_emit_and_receive() {
        let (bus, mut rx) = EventBus::new(16);
        bus.emit(AppEvent::Dialogue(DialogueEvent::ZhToken {
            text: "こんにちは".into(),
        }));

        let event = rx.recv().await.unwrap();
        match event {
            AppEvent::Dialogue(DialogueEvent::ZhToken { text }) => {
                assert_eq!(text, "こんにちは");
            }
            _ => panic!("wrong event"),
        }
    }

    #[tokio::test]
    async fn test_multiple_subscribers() {
        let (bus, mut rx1) = EventBus::new(16);
        let mut rx2 = bus.subscribe();
        bus.emit(AppEvent::Ui(UiEvent::BubbleHide));

        rx1.recv().await.unwrap();
        rx2.recv().await.unwrap();
    }

    #[tokio::test]
    async fn test_emit_object_event() {
        let (bus, mut rx) = EventBus::new(16);
        let event = ObjectEvent::new(
            "evt_test",
            "engine.dialogue",
            crate::interface::EventKind::OutputStarted,
        )
        .with_correlation("turn_test")
        .with_status(crate::interface::OperationStatus::Started);

        bus.emit_object(event);

        match rx.recv().await.unwrap() {
            AppEvent::Object(event) => {
                assert_eq!(event.id, "evt_test");
                assert_eq!(event.correlation_id.as_deref(), Some("turn_test"));
            }
            _ => panic!("wrong event"),
        }
    }

    #[tokio::test]
    async fn test_legacy_event_is_mirrored_with_context() {
        let (bus, mut rx) = EventBus::new(16);
        let scoped = bus.with_context(
            "engine.dialogue",
            Some("ui.frontend".into()),
            Some("turn_test".into()),
            Some("cmd_test".into()),
        );

        scoped.emit(AppEvent::Dialogue(DialogueEvent::ZhToken {
            text: "你好".into(),
        }));

        match rx.recv().await.unwrap() {
            AppEvent::Dialogue(DialogueEvent::ZhToken { text }) => assert_eq!(text, "你好"),
            _ => panic!("wrong legacy event"),
        }

        match rx.recv().await.unwrap() {
            AppEvent::Object(event) => {
                assert_eq!(event.source, "engine.dialogue");
                assert_eq!(event.correlation_id.as_deref(), Some("turn_test"));
                assert_eq!(event.causation_id.as_deref(), Some("cmd_test"));
                assert_eq!(event.status, Some(crate::interface::OperationStatus::Delta));
                assert_eq!(event.payload["event"], "zh_token");
            }
            _ => panic!("legacy event was not mirrored"),
        }
    }

    #[tokio::test]
    async fn dialogue_context_routes_every_mirrored_turn_event() {
        let (bus, mut rx) = EventBus::new(8);
        let scoped = bus.with_dialogue_context(
            "engine.dialogue",
            Some("ui.frontend".into()),
            Some("turn_roleplay".into()),
            Some("cmd_roleplay".into()),
            "roleplay.default",
            "roleplay",
        );

        scoped.emit(AppEvent::Dialogue(DialogueEvent::StreamFinished));
        let _legacy = rx.recv().await.unwrap();
        let AppEvent::Object(event) = rx.recv().await.unwrap() else {
            panic!("expected mirrored object event");
        };
        assert_eq!(event.correlation_id.as_deref(), Some("turn_roleplay"));
        assert_eq!(event.payload["session_id"], "roleplay.default");
        assert_eq!(event.payload["surface_mode"], "roleplay");
        assert_eq!(event.payload["event"], "stream_finished");

        scoped.emit(AppEvent::Dialogue(DialogueEvent::RpOutputFinalized {
            has_speech: true,
        }));
        let _legacy = rx.recv().await.unwrap();
        let AppEvent::Object(event) = rx.recv().await.unwrap() else {
            panic!("expected routed RP finalization event");
        };
        assert_eq!(event.correlation_id.as_deref(), Some("turn_roleplay"));
        assert_eq!(event.payload["session_id"], "roleplay.default");
        assert_eq!(event.payload["surface_mode"], "roleplay");
        assert_eq!(event.payload["event"], "rp_output_finalized");
        assert_eq!(event.payload["has_speech"], true);
    }

    #[tokio::test]
    async fn test_skin_changed_event_emission_and_mirror() {
        let (bus, mut rx) = EventBus::new(16);
        let scoped = bus.with_context(
            "runtime.elaina",
            Some("ui.frontend".into()),
            Some("corr_skin".into()),
            Some("cmd_skin".into()),
        );

        scoped.emit(AppEvent::Ui(UiEvent::SkinChanged {
            path: "/Characters/Elaina/Outfits/summer.psd".into(),
            is_preview: false,
        }));

        // Legacy event received first
        match rx.recv().await.unwrap() {
            AppEvent::Ui(UiEvent::SkinChanged { path, is_preview }) => {
                assert_eq!(path, "/Characters/Elaina/Outfits/summer.psd");
                assert!(!is_preview);
            }
            _ => panic!("expected SkinChanged event"),
        }

        // Mirrored object event received next
        match rx.recv().await.unwrap() {
            AppEvent::Object(event) => {
                assert_eq!(event.source, "runtime.elaina");
                assert_eq!(event.correlation_id.as_deref(), Some("corr_skin"));
                assert_eq!(event.causation_id.as_deref(), Some("cmd_skin"));
                assert_eq!(event.status, Some(crate::interface::OperationStatus::Delta));
                assert_eq!(event.payload["domain"], "ui");
                assert_eq!(event.payload["event"], "skin_changed");
                assert_eq!(
                    event.payload["path"],
                    "/Characters/Elaina/Outfits/summer.psd"
                );
            }
            _ => panic!("skin_changed event was not mirrored"),
        }
    }

    #[tokio::test]
    async fn test_skin_cache_refreshed_is_distinct_from_skin_changed() {
        let (bus, mut rx) = EventBus::new(16);
        bus.emit(AppEvent::Ui(UiEvent::SkinCacheRefreshed {
            path: "Clothing/海风/海风.psd".into(),
        }));

        match rx.recv().await.unwrap() {
            AppEvent::Ui(UiEvent::SkinCacheRefreshed { path }) => {
                assert_eq!(path, "Clothing/海风/海风.psd");
            }
            _ => panic!("expected SkinCacheRefreshed event"),
        }

        match rx.recv().await.unwrap() {
            AppEvent::Object(event) => {
                assert_eq!(event.payload["event"], "skin_cache_refreshed");
                assert_eq!(event.payload["path"], "Clothing/海风/海风.psd");
            }
            _ => panic!("skin_cache_refreshed event was not mirrored"),
        }
    }
}
