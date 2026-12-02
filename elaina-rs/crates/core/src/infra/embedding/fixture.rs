//! A deterministic embedder for tests and the debug smoke: each token of the
//! resources tokenizer adds to one of 64 values, so texts that share words
//! are close. No model and no process.
use crate::interface::embedding::{EmbedRole, EmbedderState, TextEmbedder};
use crate::Result;
use futures::future::BoxFuture;

fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut ascii = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            ascii.push(ch.to_ascii_lowercase());
        } else {
            if !ascii.is_empty() {
                out.push(std::mem::take(&mut ascii));
            }
            if !ch.is_whitespace() && !ch.is_ascii_punctuation() {
                out.push(ch.to_string());
            }
        }
    }
    if !ascii.is_empty() {
        out.push(ascii);
    }
    out
}

pub const FIXTURE_IDENTITY: &str = "fixture::hashed-tokens::v1";
const DIMENSION: usize = 64;

pub struct FixtureEmbedder;

/// FNV-1a, stable across runs and platforms.
fn bucket(token: &str) -> usize {
    let hash = token.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    (hash % DIMENSION as u64) as usize
}

/// The unit vector of `text`'s token counts; a text without tokens points
/// along the first axis.
pub fn fixture_vector(text: &str) -> Vec<f32> {
    let mut vector = vec![0.0_f32; DIMENSION];
    for token in tokens(text) {
        vector[bucket(&token)] += 1.0;
    }
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm == 0.0 {
        vector[0] = 1.0;
    } else {
        vector.iter_mut().for_each(|value| *value /= norm);
    }
    vector
}

impl TextEmbedder for FixtureEmbedder {
    fn identity(&self) -> &str {
        FIXTURE_IDENTITY
    }
    fn state(&self) -> EmbedderState {
        EmbedderState::Ready
    }
    fn embed<'a>(
        &'a self,
        _role: EmbedRole,
        texts: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<Vec<f32>>>> {
        Box::pin(async move { Ok(texts.iter().map(|text| fixture_vector(text)).collect()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cosine(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(a, b)| a * b).sum()
    }

    #[test]
    fn shared_words_are_closer_than_unrelated_text() {
        let query = fixture_vector("魔女 旅行");
        let near = fixture_vector("一位魔女的旅行日记");
        let far = fixture_vector("database migration checklist");
        assert!(cosine(&query, &near) > cosine(&query, &far));
        assert_eq!(fixture_vector("same text"), fixture_vector("same text"));
        let norm: f32 = near.iter().map(|v| v * v).sum();
        assert!((norm - 1.0).abs() < 1e-5);
        assert_eq!(fixture_vector("")[0], 1.0);
    }
}
