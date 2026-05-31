use super::parsed_reply::ParsedReply;
use super::ReplyProcessor;
use crate::Result;

pub struct StripInnerVoice;

impl ReplyProcessor for StripInnerVoice {
    fn process(&self, reply: &mut ParsedReply) -> Result<()> {
        reply.voice_text = strip_inner_voice_str(&reply.voice_text);
        Ok(())
    }
}

fn strip_inner_voice_str(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut skip_until: Option<char> = None;

    for ch in text.chars() {
        match skip_until {
            Some(end) if ch == end => skip_until = None,
            Some(_) => {}
            None => match ch {
                '(' => skip_until = Some(')'),
                '（' => skip_until = Some('）'),
                '[' => skip_until = Some(']'),
                '【' => skip_until = Some('】'),
                _ => output.push(ch),
            },
        }
    }

    output.trim().to_string()
}
