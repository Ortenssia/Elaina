use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;

use crate::backend::{
    finalize_clauses_output, BackendCapability, CapabilityStatus, NativeTtsBackend,
};
use crate::bundle::BundleStatus;
use crate::prosody::resolve_prosody_preset;
use crate::text_frontend::{
    normalize_v4_punctuation, sanitize_en_to_katakana, split_clauses_with_context,
};
use crate::{NativeTtsConfig, NativeTtsError, Result, SynthesisOutput, SynthesisRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerState {
    L0Active,
    L1WarmStandby,
    L2DeepSleep,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeTtsStatus {
    pub power_state: PowerState,
    pub capability: BackendCapability,
    pub bundle_ready: bool,
    pub epoch: u64,
}

enum ActorCommand {
    Prewarm(mpsc::Sender<Result<()>>),
    Synthesize {
        req: SynthesisRequest,
        expected_epoch: u64,
        cancel_flag: Option<Arc<AtomicBool>>,
        reply: mpsc::Sender<Result<SynthesisOutput>>,
    },
    DemoteL1(mpsc::Sender<Result<()>>),
    UnloadL2(mpsc::Sender<Result<()>>),
    Status(mpsc::Sender<NativeTtsStatus>),
    Shutdown,
}

/// Handle to the dedicated single-OS-thread native TTS actor.
/// Boots in `L2DeepSleep` (zero VRAM, zero polling) and uses `AtomicU64` epoch
/// bumping for sub-millisecond barge-in cancellation.
#[derive(Clone)]
pub struct TtsActorHandle {
    tx: Option<mpsc::Sender<ActorCommand>>,
    unavailable: Option<(BackendCapability, bool)>,
    epoch: Arc<AtomicU64>,
    _thread: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl TtsActorHandle {
    pub fn spawn<B: NativeTtsBackend + 'static>(
        config: NativeTtsConfig,
        bundle: BundleStatus,
        mut backend: B,
    ) -> Self {
        let epoch = Arc::new(AtomicU64::new(1));
        let capability = backend.capability();
        if capability.status == CapabilityStatus::Unsupported {
            return Self {
                tx: None,
                unavailable: Some((capability, bundle.ready)),
                epoch,
                _thread: Arc::new(Mutex::new(None)),
            };
        }
        let (tx, rx) = mpsc::channel::<ActorCommand>();
        let actor_epoch = Arc::clone(&epoch);

        let handle = std::thread::Builder::new()
            .name("elaina-tts-native-actor".into())
            .spawn(move || {
                let mut power_state = PowerState::L2DeepSleep;
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        ActorCommand::Prewarm(reply) => {
                            let res = ensure_l0_active(&mut power_state, &bundle, &mut backend, true);
                            let _ = reply.send(res);
                        }
                        ActorCommand::Synthesize {
                            req,
                            expected_epoch,
                            cancel_flag,
                            reply,
                        } => {
                            let res = run_synthesis(
                                &config,
                                &bundle,
                                &mut backend,
                                &mut power_state,
                                &actor_epoch,
                                expected_epoch,
                                cancel_flag.as_ref(),
                                req,
                            );
                            let _ = reply.send(res);
                        }
                        ActorCommand::DemoteL1(reply) => {
                            let res = if power_state == PowerState::L0Active {
                                let r = backend.demote_l1();
                                if r.is_ok() {
                                    power_state = PowerState::L1WarmStandby;
                                }
                                r
                            } else {
                                Ok(())
                            };
                            let _ = reply.send(res);
                        }
                        ActorCommand::UnloadL2(reply) => {
                            let res = if power_state != PowerState::L2DeepSleep {
                                let r = backend.unload_l2();
                                if r.is_ok() {
                                    power_state = PowerState::L2DeepSleep;
                                }
                                r
                            } else {
                                Ok(())
                            };
                            let _ = reply.send(res);
                        }
                        ActorCommand::Status(reply) => {
                            let _ = reply.send(NativeTtsStatus {
                                power_state,
                                capability: backend.capability(),
                                bundle_ready: bundle.ready,
                                epoch: actor_epoch.load(Ordering::Acquire),
                            });
                        }
                        ActorCommand::Shutdown => {
                            if power_state != PowerState::L2DeepSleep {
                                let _ = backend.unload_l2();
                            }
                            break;
                        }
                    }
                }
            })
            .expect("spawn elaina-tts-native-actor");

        Self {
            tx: Some(tx),
            unavailable: None,
            epoch,
            _thread: Arc::new(Mutex::new(Some(handle))),
        }
    }

    pub fn prewarm(&self) -> Result<()> {
        let Some(sender) = self.tx.as_ref() else {
            let reason = self
                .unavailable
                .as_ref()
                .map(|(cap, _)| cap.reason.clone())
                .unwrap_or_else(|| "Native TTS backend unavailable".into());
            return Err(NativeTtsError::RuntimeUnsupported(reason));
        };
        let (tx, rx) = mpsc::channel();
        sender
            .send(ActorCommand::Prewarm(tx))
            .map_err(|_| NativeTtsError::Backend("Native TTS actor channel closed".into()))?;
        rx.recv()
            .map_err(|_| NativeTtsError::Backend("Native TTS actor disconnected".into()))?
    }

    /// Trigger non-blocking speculative prewarm on message submit.
    pub fn prewarm_async(&self) {
        if let Some(sender) = self.tx.as_ref() {
            let (tx, _rx) = mpsc::channel();
            let _ = sender.send(ActorCommand::Prewarm(tx));
        }
    }

    pub fn synthesize(
        &self,
        req: SynthesisRequest,
        cancel_flag: Option<Arc<AtomicBool>>,
    ) -> Result<SynthesisOutput> {
        let Some(sender) = self.tx.as_ref() else {
            let reason = self
                .unavailable
                .as_ref()
                .map(|(cap, _)| cap.reason.clone())
                .unwrap_or_else(|| "Native TTS backend unavailable".into());
            return Err(NativeTtsError::RuntimeUnsupported(reason));
        };
        let expected_epoch = self.epoch.load(Ordering::Acquire);
        let (tx, rx) = mpsc::channel();
        sender
            .send(ActorCommand::Synthesize {
                req,
                expected_epoch,
                cancel_flag,
                reply: tx,
            })
            .map_err(|_| NativeTtsError::Backend("Native TTS actor channel closed".into()))?;
        rx.recv()
            .map_err(|_| NativeTtsError::Backend("Native TTS actor disconnected".into()))?
    }

    /// Sub-millisecond barge-in: bumps the atomic epoch without blocking on CUDA locks.
    pub fn interrupt(&self) -> u64 {
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn demote_l1(&self) -> Result<()> {
        let Some(sender) = self.tx.as_ref() else {
            return Ok(());
        };
        let (tx, rx) = mpsc::channel();
        sender
            .send(ActorCommand::DemoteL1(tx))
            .map_err(|_| NativeTtsError::Backend("Native TTS actor channel closed".into()))?;
        rx.recv()
            .map_err(|_| NativeTtsError::Backend("Native TTS actor disconnected".into()))?
    }

    pub fn unload_l2(&self) -> Result<()> {
        let Some(sender) = self.tx.as_ref() else {
            return Ok(());
        };
        let (tx, rx) = mpsc::channel();
        sender
            .send(ActorCommand::UnloadL2(tx))
            .map_err(|_| NativeTtsError::Backend("Native TTS actor channel closed".into()))?;
        rx.recv()
            .map_err(|_| NativeTtsError::Backend("Native TTS actor disconnected".into()))?
    }

    pub fn status(&self) -> Result<NativeTtsStatus> {
        let Some(sender) = self.tx.as_ref() else {
            let (capability, bundle_ready) = self.unavailable.clone().unwrap_or_else(|| {
                (
                    BackendCapability {
                        backend_id: "unavailable".into(),
                        status: CapabilityStatus::Unsupported,
                        reason: "Native TTS backend unavailable".into(),
                    },
                    false,
                )
            });
            return Ok(NativeTtsStatus {
                power_state: PowerState::L2DeepSleep,
                capability,
                bundle_ready,
                epoch: self.epoch.load(Ordering::Acquire),
            });
        };
        let (tx, rx) = mpsc::channel();
        sender
            .send(ActorCommand::Status(tx))
            .map_err(|_| NativeTtsError::Backend("Native TTS actor channel closed".into()))?;
        rx.recv()
            .map_err(|_| NativeTtsError::Backend("Native TTS actor disconnected".into()))
    }

    pub fn shutdown(&self) {
        if let Some(sender) = self.tx.as_ref() {
            let _ = sender.send(ActorCommand::Shutdown);
        }
    }
}

fn ensure_l0_active(
    power_state: &mut PowerState,
    bundle: &BundleStatus,
    backend: &mut dyn NativeTtsBackend,
    pulse: bool,
) -> Result<()> {
    let Some(paths) = bundle.paths.as_ref() else {
        return Err(NativeTtsError::BundleUnavailable(format!(
            "Missing native ONNX bundle files: {}",
            bundle.missing_files.join(", ")
        )));
    };
    if *power_state != PowerState::L0Active {
        backend.load_l0(paths)?;
        *power_state = PowerState::L0Active;
    }
    if pulse {
        backend.prewarm_pulse()?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_synthesis(
    config: &NativeTtsConfig,
    bundle: &BundleStatus,
    backend: &mut dyn NativeTtsBackend,
    power_state: &mut PowerState,
    actor_epoch: &Arc<AtomicU64>,
    expected_epoch: u64,
    cancel_flag: Option<&Arc<AtomicBool>>,
    req: SynthesisRequest,
) -> Result<SynthesisOutput> {
    if actor_epoch.load(Ordering::Acquire) != expected_epoch
        || cancel_flag.is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return Err(NativeTtsError::Cancelled);
    }

    ensure_l0_active(power_state, bundle, backend, false)?;

    let sanitized = sanitize_en_to_katakana(&req.text);
    let normalized = normalize_v4_punctuation(&sanitized);
    let clauses = split_clauses_with_context(&normalized, 6, 4);
    if clauses.is_empty() {
        return Err(NativeTtsError::Backend("No speakable clauses after normalization".into()));
    }

    let prosody = resolve_prosody_preset(
        &req.mood,
        req.prosody_anchor.as_deref(),
        req.style_weight,
        req.speed,
        req.tuning,
    );

    let mut clauses_pcm = Vec::with_capacity(clauses.len());
    for clause in &clauses {
        if actor_epoch.load(Ordering::Acquire) != expected_epoch
            || cancel_flag.is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(NativeTtsError::Cancelled);
        }
        let pcm = backend.synthesize_clause(
            clause,
            &prosody,
            req.assist_text.as_deref(),
            actor_epoch,
            expected_epoch,
        )?;
        clauses_pcm.push(pcm);
    }

    let cap = backend.capability();
    Ok(finalize_clauses_output(
        clauses_pcm,
        config.sample_rate,
        cap.backend_id,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::MockTestBackend;
    use crate::bundle::{ExportManifestMeta, NativeBundlePaths};
    use std::path::PathBuf;

    fn ready_bundle() -> BundleStatus {
        BundleStatus {
            ready: true,
            searched_dirs: vec![PathBuf::from("Voice/Engines/ElainaNative")],
            missing_files: Vec::new(),
            paths: Some(NativeBundlePaths {
                root_dir: PathBuf::from("Voice/Engines/ElainaNative"),
                deberta_onnx: PathBuf::from("deberta_fused_192.onnx"),
                engine1_onnx: PathBuf::from("engine1_latent_z.onnx"),
                engine2_onnx: PathBuf::from("engine2_vocoder_64f.onnx"),
                reference_anchors: None,
                tokenizer_json: None,
                lexicon_dic: None,
                manifest: ExportManifestMeta::default(),
                acoustic_onnx: None,
                style_vectors_npy: None,
                vocab_txt: None,
                ort_dylib_dir: None,
                jpreprocess_dict_dir: None,
            }),
        }
    }

    #[test]
    fn actor_lifecycle_boots_in_l2_prewarms_synthesizes_and_demotes() {
        let actor = TtsActorHandle::spawn(
            NativeTtsConfig::default(),
            ready_bundle(),
            MockTestBackend::default(),
        );
        assert_eq!(actor.status().unwrap().power_state, PowerState::L2DeepSleep);
        actor.prewarm().unwrap();
        assert_eq!(actor.status().unwrap().power_state, PowerState::L0Active);

        let output = actor
            .synthesize(
                SynthesisRequest {
                    text: "Rustで推論します。すごいですね！".into(),
                    mood: "Smug".into(),
                    assist_text: Some("得意げに".into()),
                    prosody_anchor: None,
                    style_weight: Some(0.85),
                    speed: None,
                    tuning: None,
                },
                None,
            )
            .unwrap();
        assert_eq!(&output.wav_bytes[0..4], b"RIFF");
        assert!(output.duration_ms > 0);
        assert!(!output.lip_sync_frames.is_empty());

        actor.demote_l1().unwrap();
        assert_eq!(actor.status().unwrap().power_state, PowerState::L1WarmStandby);
        actor.unload_l2().unwrap();
        assert_eq!(actor.status().unwrap().power_state, PowerState::L2DeepSleep);
    }

    #[test]
    fn epoch_barge_in_cancels_pending_synthesis_cleanly() {
        let actor = TtsActorHandle::spawn(
            NativeTtsConfig::default(),
            ready_bundle(),
            MockTestBackend::default(),
        );
        let cancel_flag = Arc::new(AtomicBool::new(true));
        let err = actor
            .synthesize(
                SynthesisRequest {
                    text: "こんにちは。".into(),
                    mood: "Normal".into(),
                    assist_text: None,
                    prosody_anchor: None,
                    style_weight: None,
                    speed: None,
                    tuning: None,
                },
                Some(cancel_flag),
            )
            .unwrap_err();
        assert!(matches!(err, NativeTtsError::Cancelled));
        let new_epoch = actor.interrupt();
        assert!(new_epoch >= 2);
    }
}
