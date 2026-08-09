//! Stable sentence boundary detection for incremental speech synthesis.

/// Buffers streamed text and emits only complete, speakable sentence-sized
/// chunks. Provider validation remains the caller's responsibility.
#[derive(Debug, Clone)]
pub struct StableSentenceCommitter {
    pending: String,
    max_pending_chars: usize,
}

impl Default for StableSentenceCommitter {
    fn default() -> Self {
        Self {
            pending: String::new(),
            max_pending_chars: 200,
        }
    }
}

impl StableSentenceCommitter {
    pub fn new(max_pending_chars: usize) -> Self {
        Self {
            pending: String::new(),
            max_pending_chars,
        }
    }

    pub fn feed(&mut self, chunk: &str) -> Vec<String> {
        self.pending.push_str(chunk);
        let mut committed = Vec::new();
        while let Some(index) = next_sentence_boundary(&self.pending) {
            let split_at = index
                + self.pending[index..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
            let sentence: String = self.pending.drain(..split_at).collect();
            let sentence = sentence.trim();
            if !sentence.is_empty() {
                committed.push(sentence.to_string());
            }
        }

        if self.pending.chars().count() > self.max_pending_chars {
            if let Some(forced) = force_flush(&mut self.pending, self.max_pending_chars) {
                committed.push(forced);
            }
        }
        committed
    }

    pub fn finalize(&mut self) -> Option<String> {
        let rest = self.pending.trim().to_string();
        self.pending.clear();
        (!rest.is_empty()).then_some(rest)
    }
}

fn next_sentence_boundary(text: &str) -> Option<usize> {
    text.char_indices().find_map(|(index, ch)| {
        matches!(ch, '.' | '。' | '!' | '?' | '！' | '？' | '…').then_some(index)
    })
}

fn force_flush(pending: &mut String, max_chars: usize) -> Option<String> {
    let safe = ['、', ',', '，', ';', '；', ' ', '\u{3000}'];
    let byte_limit = pending
        .char_indices()
        .nth(max_chars)
        .map(|(index, _)| index)
        .unwrap_or(pending.len());
    let cut = pending[..byte_limit]
        .char_indices()
        .filter(|(_, ch)| safe.contains(ch))
        .last()
        .map(|(index, ch)| index + ch.len_utf8());
    let at = cut?;
    let head: String = pending.drain(..at).collect();
    let head = head.trim().to_string();
    (!head.is_empty()).then_some(head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_only_after_a_sentence_boundary() {
        let mut committer = StableSentenceCommitter::default();
        assert!(committer.feed("Hello").is_empty());
        assert_eq!(committer.feed(" world."), vec!["Hello world."]);
    }

    #[test]
    fn handles_cjk_boundaries_and_multiple_sentences() {
        let mut committer = StableSentenceCommitter::default();
        assert_eq!(
            committer.feed("こんにちは。世界！"),
            vec!["こんにちは。", "世界！"]
        );
    }

    #[test]
    fn finalize_emits_remaining_text_once() {
        let mut committer = StableSentenceCommitter::default();
        assert!(committer.feed("No boundary").is_empty());
        assert_eq!(committer.finalize().as_deref(), Some("No boundary"));
        assert!(committer.finalize().is_none());
    }

    #[test]
    fn long_pending_text_flushes_at_a_safe_boundary() {
        let mut committer = StableSentenceCommitter::new(10);
        let output = committer.feed("abc, defghijklmnopqrst");
        assert_eq!(output, vec!["abc,"]);
        assert_eq!(committer.finalize().as_deref(), Some("defghijklmnopqrst"));
    }
}
