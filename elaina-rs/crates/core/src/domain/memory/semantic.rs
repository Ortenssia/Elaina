/// FNV-1a 64-bit hash of text, used for stable embedding cache keys.
pub fn stable_text_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Cosine similarity between two equal-length, non-empty float vectors.
pub fn cosine_similarity(v1: &[f32], v2: &[f32]) -> f32 {
    if v1.len() != v2.len() || v1.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut norm_a = 0.0;
    let mut norm_b = 0.0;
    for i in 0..v1.len() {
        dot += v1[i] * v2[i];
        norm_a += v1[i] * v1[i];
        norm_b += v2[i] * v2[i];
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    dot / (norm_a.sqrt() * norm_b.sqrt())
}

/// Cache with the immutable vector; preserves the original norm reduction order.
pub fn vector_norm(vector: &[f32]) -> f32 {
    let mut squared = 0.0;
    for &value in vector {
        squared += value * value;
    }
    squared.sqrt()
}

type DotKernel = fn(&[f32], &[f32]) -> f32;

/// One query preparation shared by all candidates in a ranking pass.
pub struct CosineQuery<'a> {
    values: &'a [f32],
    norm: f32,
    dot: DotKernel,
}

impl<'a> CosineQuery<'a> {
    pub fn new(values: &'a [f32], norm: f32, candidates: usize) -> Self {
        Self {
            values,
            norm,
            dot: select_dot_kernel(values.len(), candidates),
        }
    }

    pub fn score(&self, values: &[f32], norm: f32) -> f32 {
        if self.values.len() != values.len() || values.is_empty() || self.norm == 0.0 || norm == 0.0
        {
            return 0.0;
        }
        (self.dot)(self.values, values) / (self.norm * norm)
    }
}

fn dot_scalar(left: &[f32], right: &[f32]) -> f32 {
    let mut sum = 0.0;
    for index in 0..left.len() {
        sum += left[index] * right[index];
    }
    sum
}

fn select_dot_kernel(dimensions: usize, candidates: usize) -> DotKernel {
    // Unoptimized intrinsic wrappers/spills regress the deployed Debug build.
    // Keep the measured scalar path there; optimized large batches dispatch by CPU.
    // Small batches showed no repeatable SIMD benefit in the paired fixture.
    #[cfg(all(
        not(debug_assertions),
        any(target_arch = "x86", target_arch = "x86_64")
    ))]
    if dimensions >= 128 && candidates >= 512 && std::is_x86_feature_detected!("avx2") {
        return dot_avx2_dispatch;
    }
    let _ = (dimensions, candidates);
    dot_scalar
}

#[cfg(all(
    not(debug_assertions),
    any(target_arch = "x86", target_arch = "x86_64")
))]
fn dot_avx2_dispatch(left: &[f32], right: &[f32]) -> f32 {
    // Selected only after runtime feature detection. CosineQuery checks lengths.
    unsafe { dot_avx2(left, right) }
}

#[cfg(all(
    any(test, not(debug_assertions)),
    any(target_arch = "x86", target_arch = "x86_64")
))]
#[target_feature(enable = "avx2")]
unsafe fn dot_avx2(left: &[f32], right: &[f32]) -> f32 {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::*;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::*;

    let mut sum = 0.0;
    let mut offset = 0;
    while offset + 8 <= left.len() {
        let a = _mm256_loadu_ps(left.as_ptr().add(offset));
        let b = _mm256_loadu_ps(right.as_ptr().add(offset));
        let products = _mm256_mul_ps(a, b);
        let mut lanes = [0.0; 8];
        _mm256_storeu_ps(lanes.as_mut_ptr(), products);
        // Deliberately retain scalar reduction order: thresholds and ties must
        // remain bit-for-bit identical, including cancellation-heavy inputs.
        sum += lanes[0];
        sum += lanes[1];
        sum += lanes[2];
        sum += lanes[3];
        sum += lanes[4];
        sum += lanes[5];
        sum += lanes[6];
        sum += lanes[7];
        offset += 8;
    }
    for index in offset..left.len() {
        sum += left[index] * right[index];
    }
    sum
}

#[cfg(test)]
#[path = "semantic/vector_tests.rs"]
mod vector_tests;
