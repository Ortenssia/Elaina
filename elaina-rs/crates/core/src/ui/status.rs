use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StatusState {
    pub text: String,
    pub color: String,
}

impl StatusState {
    pub fn set_status(&mut self, status: &str) {
        self.text = status.to_string();
        self.color = match status {
            "ready" => "bg-green-500/80 border-green-400".into(),
            "thinking" => "bg-amber-500/80 border-amber-400 animate-pulse".into(),
            "synthesizing" => "bg-indigo-500/80 border-indigo-400 animate-pulse".into(),
            "speaking" => "bg-purple-500/80 border-purple-400 animate-bounce".into(),
            "error" => "bg-red-500/80 border-red-400".into(),
            _ => "bg-zinc-500/80 border-zinc-400".into(),
        };
    }
}
