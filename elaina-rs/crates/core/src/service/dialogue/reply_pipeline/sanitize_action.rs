use super::parsed_reply::ParsedReply;
use super::ReplyProcessor;
use crate::Result;

pub struct SanitizeAction;

impl ReplyProcessor for SanitizeAction {
    fn process(&self, reply: &mut ParsedReply) -> Result<()> {
        let mut clean_labels = Vec::new();
        for label in &reply.action_labels {
            let sanitized = sanitize_single_action(label);
            if !sanitized.is_empty() && sanitized != "none" {
                clean_labels.push(sanitized);
            }
        }
        reply.action_labels = clean_labels;
        Ok(())
    }
}

fn sanitize_single_action(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
        .collect::<String>()
}

pub fn sanitize_action_text(text: &str) -> String {
    let actions = text
        .split(',')
        .map(sanitize_single_action)
        .filter(|part| !part.is_empty() && part != "none")
        .take(4)
        .collect::<Vec<_>>();
    if actions.is_empty() {
        "none".to_string()
    } else {
        actions.join(",")
    }
}
