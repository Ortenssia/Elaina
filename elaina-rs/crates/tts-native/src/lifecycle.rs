use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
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

impl PowerState {
    fn to_u8(self) -> u8 {
        match self {
            Self::L0Active => 0,
            Self::L1WarmStandby => 1,
            Self::L2DeepSleep => 2,
        }
    }

    fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::L0Active,
            1 => Self::L1WarmStandby,
            _ => Self::L2DeepSleep,
        }
    }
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
    Shutdown,
}

/// Handle to the dedicated single-OS-thread native TTS actor.
/// Boots in `L2DeepSleep` (zero VRAM, zero polling) and uses `AtomicU64` epoch
/// bumping for sub-millisecond barge-in cancellation.
#[derive(Clone)]
pub struct TtsActorHandle {
    tx: Option<mpsc::Sender<ActorCommand>>,
    capability: BackendCapability,
    bundle_ready: bool,
    power_state: Arc<AtomicU8>,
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
        let power_state_atomic = Arc::new(AtomicU8::new(PowerState::L2DeepSleep.to_u8()));
        let capability = backend.capability();
        let bundle_ready = bundle.ready;
        if capability.status == CapabilityStatus::Unsupported {
            return Self {
                tx: None,
                capability,
                bundle_ready,
                power_state: power_state_atomic,
                epoch,
                _thread: Arc::new(Mutex::new(None)),
            };
        }
        let (tx, rx) = mpsc::channel::<ActorCommand>();
        let actor_epoch = Arc::clone(&epoch);
        let actor_power_state = Arc::clone(&power_state_atomic);
        let handle = std::thread::Builder::new()
            .name("elaina-tts-native-actor".into())
            .spawn(move || {
                let mut power_state = PowerState::L2DeepSleep;
                let idle_unload = if config.idle_unload_secs > 0 {
                    Some(std::time::Duration::from_secs(config.idle_unload_secs))
                } else {
                    None
                };
                loop {
                    let cmd = match (power_state, idle_unload) {
                        (PowerState::L2DeepSleep, _) | (_, None) => match rx.recv() {
                            Ok(c) => c,
                            Err(_) => break,
                        },
                        (_, Some(timeout)) => match rx.recv_timeout(timeout) {
                            Ok(c) => c,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                let _ = backend.unload_l2();
                                power_state = PowerState::L2DeepSleep;
                                actor_power_state.store(power_state.to_u8(), Ordering::Release);
                                continue;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        },
                    };
                    match cmd {
                        ActorCommand::Prewarm(reply) => {
                            let res = ensure_l0_active(&mut power_state, &bundle, &mut backend, true);
                            actor_power_state.store(power_state.to_u8(), Ordering::Release);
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
                            actor_power_state.store(power_state.to_u8(), Ordering::Release);
                            let _ = reply.send(res);
                        }
                        ActorCommand::DemoteL1(reply) => {
                            let res = if power_state == PowerState::L0Active {
                                let r = backend.demote_l1();
                                if r.is_ok() {
                                    power_state = PowerState::L1WarmStandby;
                                    actor_power_state.store(power_state.to_u8(), Ordering::Release);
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
                                    actor_power_state.store(power_state.to_u8(), Ordering::Release);
                                }
                                r
                            } else {
                                Ok(())
                            };
                            let _ = reply.send(res);
                        }
                        ActorCommand::Shutdown => {
                            if power_state != PowerState::L2DeepSleep {
                                let _ = backend.unload_l2();
                                power_state = PowerState::L2DeepSleep;
                                actor_power_state.store(power_state.to_u8(), Ordering::Release);
                            }
                            break;
                        }
                    }
                }
            })
            .expect("spawn elaina-tts-native-actor");

        Self {
            tx: Some(tx),
            capability,
            bundle_ready,
            power_state: power_state_atomic,
            epoch,
            _thread: Arc::new(Mutex::new(Some(handle))),
        }
    }

    pub fn prewarm(&self) -> Result<()> {
        let Some(sender) = self.tx.as_ref() else {
            return Err(NativeTtsError::RuntimeUnsupported(
                self.capability.reason.clone(),
            ));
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
            return Err(NativeTtsError::RuntimeUnsupported(
                self.capability.reason.clone(),
            ));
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

    /// Lock-free status snapshot; never blocks behind in-flight CUDA prewarm or synthesis.
    pub fn status(&self) -> Result<NativeTtsStatus> {
        Ok(NativeTtsStatus {
            power_state: PowerState::from_u8(self.power_state.load(Ordering::Acquire)),
            capability: self.capability.clone(),
            bundle_ready: self.bundle_ready,
            epoch: self.epoch.load(Ordering::Acquire),
        })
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
                ort_dml_dylib_dir: None,
                acoustic_fp16_onnx: None,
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
