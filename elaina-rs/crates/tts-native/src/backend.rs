use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::bundle::NativeBundlePaths;
use crate::chunk_ola::{extract_lip_sync_frames, stitch_clauses_crossfade};
use crate::prosody::ResolvedProsody;
use crate::text_frontend::ClauseWindow;
use crate::{NativeTtsError, Result, SynthesisOutput, DEFAULT_SAMPLE_RATE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStatus {
    Supported,
    Degraded,
    Unsupported,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendCapability {
    pub backend_id: String,
    pub status: CapabilityStatus,
    pub reason: String,
}

pub trait NativeTtsBackend: Send {
    fn capability(&self) -> BackendCapability;

    fn load_l0(&mut self, bundle: &NativeBundlePaths) -> Result<()>;

    fn prewarm_pulse(&mut self) -> Result<()> {
        Ok(())
    }

    fn demote_l1(&mut self) -> Result<()> {
        Ok(())
    }

    fn unload_l2(&mut self) -> Result<()> {
        Ok(())
    }

    fn synthesize_clause(
        &mut self,
        clause: &ClauseWindow,
        prosody: &ResolvedProsody,
        assist_text: Option<&str>,
        epoch: &Arc<AtomicU64>,
        expected_epoch: u64,
    ) -> Result<Vec<f32>>;
}

pub struct UnavailableBackend {
    pub capability: BackendCapability,
}

impl UnavailableBackend {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            capability: BackendCapability {
                backend_id: "elaina-native-unavailable".into(),
                status: CapabilityStatus::Unsupported,
                reason: reason.into(),
            },
        }
    }
}

impl NativeTtsBackend for UnavailableBackend {
    fn capability(&self) -> BackendCapability {
        self.capability.clone()
    }

    fn load_l0(&mut self, _bundle: &NativeBundlePaths) -> Result<()> {
        Err(NativeTtsError::RuntimeUnsupported(
            self.capability.reason.clone(),
        ))
    }

    fn synthesize_clause(
        &mut self,
        _clause: &ClauseWindow,
        _prosody: &ResolvedProsody,
        _assist_text: Option<&str>,
        _epoch: &Arc<AtomicU64>,
        _expected_epoch: u64,
    ) -> Result<Vec<f32>> {
        Err(NativeTtsError::RuntimeUnsupported(
            self.capability.reason.clone(),
        ))
    }
}

/// Deterministic synthetic backend for unit/lifecycle/epoch-barge-in testing.
pub struct MockTestBackend {
    pub loaded: bool,
    pub prewarm_count: usize,
    pub l1_count: usize,
    pub l2_count: usize,
    pub synthesized_clauses: Vec<String>,
}

impl Default for MockTestBackend {
    fn default() -> Self {
        Self {
            loaded: false,
            prewarm_count: 0,
            l1_count: 0,
            l2_count: 0,
            synthesized_clauses: Vec::new(),
        }
    }
}

impl NativeTtsBackend for MockTestBackend {
    fn capability(&self) -> BackendCapability {
        BackendCapability {
            backend_id: "mock-test-backend".into(),
            status: CapabilityStatus::Supported,
            reason: "Deterministic test backend".into(),
        }
    }

    fn load_l0(&mut self, _bundle: &NativeBundlePaths) -> Result<()> {
        self.loaded = true;
        Ok(())
    }

    fn prewarm_pulse(&mut self) -> Result<()> {
        self.prewarm_count += 1;
        Ok(())
    }

    fn demote_l1(&mut self) -> Result<()> {
        self.l1_count += 1;
        Ok(())
    }

    fn unload_l2(&mut self) -> Result<()> {
        self.loaded = false;
        self.l2_count += 1;
        Ok(())
    }

    fn synthesize_clause(
        &mut self,
        clause: &ClauseWindow,
        prosody: &ResolvedProsody,
        _assist_text: Option<&str>,
        epoch: &Arc<AtomicU64>,
        expected_epoch: u64,
    ) -> Result<Vec<f32>> {
        if epoch.load(Ordering::Acquire) != expected_epoch {
            return Err(NativeTtsError::Cancelled);
        }
        self.synthesized_clauses.push(clause.target_clause.clone());
        let samples = ((clause.target_clause.chars().count().max(4) as f32)
            * 1200.0
            * prosody.length_scale) as usize;
        let pcm: Vec<f32> = (0..samples)
            .map(|i| 0.2 * (2.0 * std::f32::consts::PI * 330.0 * i as f32 / DEFAULT_SAMPLE_RATE as f32).sin())
            .collect();
        Ok(pcm)
    }
}

pub fn finalize_clauses_output(
    clauses_pcm: Vec<Vec<f32>>,
    sample_rate: u32,
    backend_id: String,
) -> SynthesisOutput {
    let merged = stitch_clauses_crossfade(&clauses_pcm, sample_rate, 12);
    let duration_ms = ((merged.len() as u64 * 1000) / sample_rate.max(1) as u64) as u32;
    let lip_sync_frames = extract_lip_sync_frames(&merged, sample_rate, 60);
    let wav_bytes = crate::chunk_ola::encode_pcm_f32_to_wav(&merged, sample_rate);
    SynthesisOutput {
        wav_bytes,
        sample_rate,
        duration_ms,
        lip_sync_frames,
        backend_used: backend_id,
    }
}
