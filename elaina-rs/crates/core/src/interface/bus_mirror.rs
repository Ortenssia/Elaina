use super::event_types::{DialogueEvent, MultimodalEvent, UiEvent};
use super::{EventKind, OperationStatus, ProtocolError, ProtocolErrorKind};

pub(crate) fn mirror_dialogue_event(
    event: &DialogueEvent,
) -> (
    &'static str,
    EventKind,
    OperationStatus,
    serde_json::Value,
    Option<ProtocolError>,
) {
    match event {
        DialogueEvent::MoodChanged { mood, intimacy } => (
            "engine.dialogue",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "mood_changed",
                "mood": mood,
                "intimacy": intimacy
            }),
            None,
        ),
        DialogueEvent::ActionChanged { action } => (
            "engine.dialogue",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "action_changed",
                "action": action
            }),
            None,
        ),
        DialogueEvent::ConversationBeat { beat } => (
            "engine.stardust.conversation",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "conversation_beat",
                "beat": beat,
            }),
            None,
        ),
        DialogueEvent::CompanionBeat { beat } => (
            "engine.dialogue",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "companion_beat",
                "beat": beat,
            }),
            None,
        ),
        DialogueEvent::ConversationOutputFinalized { has_speech } => (
            "engine.stardust.conversation",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "conversation_output_finalized",
                "has_speech": has_speech,
            }),
            None,
        ),
        DialogueEvent::ZhToken { text } => (
            "engine.dialogue",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "zh_token",
                "text": text
            }),
            None,
        ),
        DialogueEvent::JaSentence { text } => (
            "engine.dialogue",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "ja_sentence",
                "text": text
            }),
            None,
        ),
        DialogueEvent::StreamFinished => (
            "engine.dialogue",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "stream_finished"
            }),
            None,
        ),
        DialogueEvent::Error { text } => (
            "engine.dialogue",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "dialogue",
                "event": "error"
            }),
            Some(ProtocolError::new(
                ProtocolErrorKind::Internal,
                "dialogue.legacy_error",
                text,
            )),
        ),
    }
}

pub(crate) fn mirror_multimodal_event(
    event: &MultimodalEvent,
) -> (
    &'static str,
    EventKind,
    OperationStatus,
    serde_json::Value,
    Option<ProtocolError>,
) {
    match event {
        MultimodalEvent::TtsIncrementalStarted {
            speech_id,
            turn_id,
            display_text,
        } => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "tts_incremental_started",
                "capability_id": "capability.speech_synthesis",
                "speech_id": speech_id,
                "turn_id": turn_id,
                "display_text": display_text,
            }),
            None,
        ),
        MultimodalEvent::TtsSegmentSynthesized {
            speech_id,
            turn_id,
            segment_id,
            sequence,
            wav_path,
            segment_text,
            duration_ms,
            pause_after_ms,
        } => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "tts_segment_synthesized",
                "capability_id": "capability.speech_synthesis",
                "speech_id": speech_id,
                "turn_id": turn_id,
                "segment_id": segment_id,
                "sequence": sequence,
                "wav_path": wav_path,
                "segment_text": segment_text,
                "duration_ms": duration_ms,
                "pause_after_ms": pause_after_ms,
            }),
            None,
        ),
        MultimodalEvent::TtsIncrementalCommitted { speech_id, turn_id } => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "tts_incremental_committed",
                "capability_id": "capability.speech_synthesis",
                "speech_id": speech_id,
                "turn_id": turn_id,
            }),
            None,
        ),
        MultimodalEvent::TtsSynthesized {
            wav_path,
            turn_id,
            voice_language,
        } => {
            let mut payload = serde_json::json!({
                "domain": "multimodal",
                "event": "tts_synthesized",
                "capability_id": "capability.speech_synthesis",
                "wav_path": wav_path
            });
            if let Some(ref tid) = turn_id {
                payload["turn_id"] = serde_json::json!(tid);
            }
            if let Some(ref lang) = voice_language {
                payload["voice_language"] = serde_json::json!(lang);
            }
            (
                "engine.multimodal",
                EventKind::OutputDelta,
                OperationStatus::Delta,
                payload,
                None,
            )
        }
        MultimodalEvent::TtsError {
            text,
            turn_id,
            voice_language,
        } => {
            let mut payload = serde_json::json!({
                "domain": "multimodal",
                "event": "tts_error",
                "capability_id": "capability.speech_synthesis"
            });
            if let Some(ref tid) = turn_id {
                payload["turn_id"] = serde_json::json!(tid);
            }
            if let Some(ref lang) = voice_language {
                payload["voice_language"] = serde_json::json!(lang);
            }
            (
                "engine.multimodal",
                EventKind::OutputDelta,
                OperationStatus::Delta,
                payload,
                Some(ProtocolError::new(
                    ProtocolErrorKind::ProviderUnavailable,
                    "tts.legacy_error",
                    text,
                )),
            )
        }
        MultimodalEvent::TtsCancelled {
            turn_id,
            voice_language,
        } => {
            let mut payload = serde_json::json!({
                "domain": "multimodal",
                "event": "tts_cancelled",
                "capability_id": "capability.speech_synthesis"
            });
            if let Some(ref tid) = turn_id {
                payload["turn_id"] = serde_json::json!(tid);
            }
            if let Some(ref lang) = voice_language {
                payload["voice_language"] = serde_json::json!(lang);
            }
            (
                "engine.multimodal",
                EventKind::OutputDelta,
                OperationStatus::Delta,
                payload,
                None,
            )
        }
        MultimodalEvent::TtsActivationState {
            operation_id,
            target_provider,
            previous_provider,
            phase,
            active_provider,
            model_status,
            switch_allowed,
            rollback_status,
            error_code,
            error_message,
        } => {
            let mut payload = serde_json::json!({
                "domain": "multimodal",
                "event": "tts_activation_state",
                "operation_id": operation_id,
                "target_provider": target_provider,
                "phase": phase,
                "model_status": model_status,
                "switch_allowed": switch_allowed,
            });
            if let Some(ref p) = previous_provider {
                payload["previous_provider"] = serde_json::json!(p);
            }
            if let Some(ref p) = active_provider {
                payload["active_provider"] = serde_json::json!(p);
            }
            if let Some(ref p) = rollback_status {
                payload["rollback_status"] = serde_json::json!(p);
            }
            if let Some(ref p) = error_code {
                payload["error_code"] = serde_json::json!(p);
            }
            if let Some(ref p) = error_message {
                payload["error_message"] = serde_json::json!(p);
            }

            (
                "engine.multimodal",
                EventKind::OutputDelta,
                OperationStatus::Delta,
                payload,
                None,
            )
        }
        MultimodalEvent::AsrResult { text } => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "asr_result",
                "capability_id": "capability.speech_recognition",
                "text": text
            }),
            None,
        ),
        MultimodalEvent::VisionResult {
            summary,
            follow_up_kind,
            capture_path,
        } => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "vision_result",
                "capability_id": "capability.vision_analysis",
                "summary": summary,
                "follow_up_kind": follow_up_kind.as_str(),
                "capture_path": capture_path
            }),
            None,
        ),
        MultimodalEvent::LipSync { mouth_open } => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "lip_sync",
                "mouth_open": mouth_open
            }),
            None,
        ),
        MultimodalEvent::AudioPlaybackStarted => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "audio_playback_started"
            }),
            None,
        ),
        MultimodalEvent::AudioPlaybackFinished => (
            "engine.multimodal",
            EventKind::OutputDelta,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "multimodal",
                "event": "audio_playback_finished"
            }),
            None,
        ),
    }
}

pub(crate) fn mirror_ui_event(
    event: &UiEvent,
) -> (
    &'static str,
    EventKind,
    OperationStatus,
    serde_json::Value,
    Option<ProtocolError>,
) {
    match event {
        UiEvent::BubbleShow { text, duration_ms } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "bubble_show",
                "text": text,
                "duration_ms": duration_ms
            }),
            None,
        ),
        UiEvent::BubbleHide => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "bubble_hide"
            }),
            None,
        ),
        UiEvent::StatusChanged { status } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "status_changed",
                "status": status
            }),
            None,
        ),
        UiEvent::IntimacyUpdated { score, level } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "intimacy_updated",
                "score": score,
                "level": level
            }),
            None,
        ),
        UiEvent::MoodUpdated { mood } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "mood_updated",
                "mood": mood
            }),
            None,
        ),
        UiEvent::SkinChanged { path, is_preview } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "skin_changed",
                "path": path,
                "is_preview": is_preview,
            }),
            None,
        ),
        UiEvent::SkinCacheRefreshed { path } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "skin_cache_refreshed",
                "path": path,
            }),
            None,
        ),
        UiEvent::WardrobeConflict { path, revision } => (
            "ui.backend",
            EventKind::SecurityAudit,
            OperationStatus::Failed,
            serde_json::json!({
                "domain": "ui",
                "event": "wardrobe_conflict",
                "path": path,
                "revision": revision,
            }),
            None,
        ),
        UiEvent::BrowserOpen { url, title } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "browser_open",
                "url": url,
                "title": title
            }),
            None,
        ),
        UiEvent::BrowserClose => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "browser_close"
            }),
            None,
        ),
        UiEvent::SettingsUpdated { settings } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "settings_updated",
                "settings": settings
            }),
            None,
        ),
        UiEvent::CharacterChanged { id } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "character_changed",
                "id": id
            }),
            None,
        ),
        UiEvent::ExternalProcessCrashed { id } => (
            "ui.backend",
            EventKind::StateChanged,
            OperationStatus::Delta,
            serde_json::json!({
                "domain": "ui",
                "event": "external_process_crashed",
                "id": id
            }),
            None,
        ),
    }
}
