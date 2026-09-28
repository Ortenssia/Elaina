//! Silent diary integration tests: real dispatch and WAV assembly, scripted TTS.
use super::*;
use crate::infra::database::postgres_activity::PostgresActivityRepository;
use crate::infra::database::postgres_memory::PostgresMemoryRepository;
use crate::infra::loader::config::RuntimeConfig;
use crate::interface::bus::EventBus;
use crate::interface::{
    AppCommand, AppObject, CommandHandler, CommandKind, CommandResult, ObjectMetadata, ObjectType,
    ProtocolError,
};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

enum Reply {
    Finished(Value),
    Accepted,
    Failed,
    Error,
}

struct SpeechFixture {
    metadata: ObjectMetadata,
    replies: Mutex<VecDeque<Reply>>,
    commands: Mutex<Vec<AppCommand>>,
}

impl AppObject for SpeechFixture {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for SpeechFixture {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            assert_eq!(command.kind, CommandKind::SpeechSynthesize);
            self.commands.lock().unwrap().push(command.clone());
            // An accepted interactive request is not a finished audio artifact.
            tokio::task::yield_now().await;
            match self.replies.lock().unwrap().pop_front().unwrap() {
                Reply::Finished(payload) => Ok(CommandResult::finished(&command, payload)),
                Reply::Accepted => Ok(CommandResult::accepted(&command)),
                Reply::Failed => Ok(CommandResult::failed(
                    &command,
                    ProtocolError::from(&crate::AppError::Other("fixture provider failed".into())),
                )),
                Reply::Error => Err(crate::AppError::Other("fixture provider failed".into())),
            }
        })
    }
}

struct Fixture {
    root: PathBuf,
    runtime: AppRuntime,
    speech: Arc<SpeechFixture>,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("diary_narration"));
        std::fs::create_dir_all(&root).unwrap();
        let (bus, _rx) = EventBus::new(32);
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let activity = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
        let mut config = RuntimeConfig::default();
        config.companion.tts_speech_language = "zh".into();
        let runtime = AppRuntime::new_with_root(
            config,
            repo,
            bus,
            Arc::new(crate::infra::vfs::VfsMount::new()),
            &root,
            activity,
        );
        let speech = Arc::new(SpeechFixture {
            metadata: ObjectMetadata::new("service.tts", ObjectType::Service, "Diary TTS fixture"),
            replies: Mutex::new(VecDeque::new()),
            commands: Mutex::new(Vec::new()),
        });
        runtime.registry.register_object(speech.clone()).unwrap();
        Self {
            root,
            runtime,
            speech,
        }
    }

    fn replies(&self, replies: impl IntoIterator<Item = Reply>) {
        self.speech.replies.lock().unwrap().extend(replies);
    }

    fn audio(&self, name: &str, sample_rate: u32, samples: &[i16]) -> PathBuf {
        let data_len = (samples.len() * 2) as u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        let path = self.root.join(name);
        std::fs::write(&path, wav).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const CONTENT: &str = r#"<p><span data-mood="Normal" data-speed="0.85">第一句。</span><span data-mood="Happy" data-speed="1.15">第二句。</span></p>"#;

#[tokio::test]
async fn diary_narration_keeps_valid_segments_after_provider_failure() {
    let fixture = Fixture::new();
    let good = fixture.audio("good.wav", 1_000, &[21, 22]);
    fixture.replies([Reply::Error, Reply::Finished(json!({"wav_path": good}))]);
    let (segments, rewrites) = collect_diary_narration_segments(CONTENT, "zh").unwrap();
    assert!(rewrites.is_empty());
    let result = fixture
        .runtime
        .synthesize_diary_narration(&segments, "zh", &fixture.root.join("assets"))
        .await
        .unwrap();
    assert_eq!(std::fs::read(result).unwrap(), std::fs::read(good).unwrap());
    assert_eq!(fixture.speech.commands.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn diary_segment_rejects_unfinished_missing_and_invalid_audio() {
    let fixture = Fixture::new();
    let invalid = fixture.root.join("invalid.wav");
    std::fs::write(&invalid, b"provider error, not WAV").unwrap();
    fixture.replies([
        Reply::Accepted,
        Reply::Finished(Value::Null),
        Reply::Finished(json!({"wav_path": " "})),
        Reply::Finished(json!({"wav_path": fixture.root.join("absent.wav")})),
        Reply::Finished(json!({"wav_path": fixture.root})),
        Reply::Finished(json!({"wav_path": invalid})),
        Reply::Failed,
    ]);
    for expected in [
        "did not finish",
        "no audio path",
        "no audio path",
        "",
        "",
        "Invalid WAV",
        "fixture provider failed",
    ] {
        let error = fixture
            .runtime
            .synthesize_speech_with_params("第一句。", "Normal", None)
            .await
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[tokio::test]
async fn diary_narration_rejects_incompatible_formats_and_empty_content() {
    let fixture = Fixture::new();
    let first = fixture.audio("first.wav", 1_000, &[11]);
    let second = fixture.audio("second.wav", 2_000, &[21]);
    fixture.replies([
        Reply::Finished(json!({"wav_path": first})),
        Reply::Finished(json!({"wav_path": second})),
    ]);
    let assets = fixture.root.join("assets");
    let (segments, _) = collect_diary_narration_segments(CONTENT, "zh").unwrap();
    let error = fixture
        .runtime
        .synthesize_diary_narration(&segments, "zh", &assets)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("incompatible formats"));
    assert!(!assets.join("narration.wav").exists());
    assert!(fixture
        .runtime
        .synthesize_diary_narration(&[], "zh", &assets)
        .await
        .is_err());
    assert_eq!(fixture.speech.commands.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn diary_narration_rewrites_chinese_spans_before_japanese_tts_dispatch() {
    let fixture = Fixture::new();
    let first = fixture.audio("first.wav", 1_000, &[11, 12]);
    let second = fixture.audio("second.wav", 1_000, &[21, 22]);
    fixture.replies([
        Reply::Finished(json!({"wav_path": first})),
        Reply::Finished(json!({"wav_path": second})),
    ]);

    let (mut segments, rewrite_indices) = collect_diary_narration_segments(CONTENT, "ja").unwrap();
    assert_eq!(rewrite_indices, [0, 1]);
    apply_diary_narration_rewrite(
        &mut segments,
        &rewrite_indices,
        r#"["今日は最初の文です。","次は二番目の文です。"]"#,
        "ja",
    )
    .unwrap();
    let output = fixture
        .runtime
        .synthesize_diary_narration(&segments, "ja", &fixture.root.join("assets"))
        .await
        .unwrap();

    assert!(output.exists());
    assert!(CONTENT.contains("第一句。"));
    let commands = fixture.speech.commands.lock().unwrap();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].payload["text"], "今日は最初の文です。");
    assert_eq!(commands[0].payload["language"], "ja");
    assert_eq!(commands[0].payload["mood"], "Normal");
    assert_eq!(commands[0].payload["speed"], 0.85);
    assert_eq!(commands[1].payload["text"], "次は二番目の文です。");
    assert_eq!(commands[1].payload["language"], "ja");
    assert_eq!(commands[1].payload["mood"], "Happy");
    assert_eq!(commands[1].payload["speed"], 1.15);
}

#[test]
fn diary_narration_rejects_invalid_rewrites_before_tts_dispatch() {
    let (mut segments, rewrite_indices) = collect_diary_narration_segments(CONTENT, "ja").unwrap();
    let original = segments
        .iter()
        .map(|segment| segment.text.clone())
        .collect::<Vec<_>>();

    let wrong_count = apply_diary_narration_rewrite(
        &mut segments,
        &rewrite_indices,
        r#"["今日は最初の文です。"]"#,
        "ja",
    )
    .unwrap_err();
    assert!(wrong_count.to_string().contains("expected 2"));
    let wrong_language = apply_diary_narration_rewrite(
        &mut segments,
        &rewrite_indices,
        r#"["今日は最初の文です。","第二句。"]"#,
        "ja",
    )
    .unwrap_err();
    assert!(wrong_language.to_string().contains("segment 1"));
    assert_eq!(
        segments
            .iter()
            .map(|segment| segment.text.clone())
            .collect::<Vec<_>>(),
        original
    );
    assert!(
        apply_diary_narration_rewrite(&mut segments, &rewrite_indices, "not JSON", "ja").is_err()
    );
    assert!(collect_diary_narration_segments("<p></p>", "ja").is_err());
}
