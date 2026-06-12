//! Action window manager — tracks open windows, participant turns, and deadlines.
//!
//! Three window modes are supported:
//! - **Sequential**: participants act one at a time in a defined order.
//! - **SimultaneousSealed**: all submit sealed actions, then all are resolved together.
//! - **Reaction**: opens after an event for rapid responses.

use std::collections::HashMap;

use crate::domain::activity::{
    ActionWindow, ActionWindowChange, ActionWindowId, ParticipantId, WindowChangeKind, WindowMode,
};

/// The runtime state of a single action window.
#[derive(Debug, Clone)]
pub(crate) enum WindowState {
    /// Sequential — tracks whose turn it is.
    Sequential {
        spec: ActionWindow,
        current_index: usize,
    },
    /// Simultaneous sealed — collects submissions.
    SimultaneousSealed {
        spec: ActionWindow,
        /// Which participants have submitted so far.
        submitted: Vec<ParticipantId>,
    },
    /// Reaction — open for limited responses after an event.
    Reaction {
        spec: ActionWindow,
        /// Participants who may still react.
        remaining: Vec<ParticipantId>,
    },
}

impl WindowState {
    pub fn spec(&self) -> &ActionWindow {
        match self {
            WindowState::Sequential { spec, .. } => spec,
            WindowState::SimultaneousSealed { spec, .. } => spec,
            WindowState::Reaction { spec, .. } => spec,
        }
    }
}

/// Manages action windows for a single Activity instance.
#[derive(Debug)]
pub struct ActionWindowManager {
    /// Active windows keyed by window ID.
    windows: HashMap<ActionWindowId, WindowState>,
    /// Ordered list of window IDs for deterministic iteration.
    order: Vec<ActionWindowId>,
}

impl ActionWindowManager {
    pub fn new() -> Self {
        Self {
            windows: HashMap::new(),
            order: Vec::new(),
        }
    }

    /// Initialize from a set of cartridge-declared windows.
    pub fn initialize(&mut self, specs: Vec<ActionWindow>) {
        for spec in specs {
            let id = spec.id.clone();
            let state = match spec.mode {
                WindowMode::Sequential => {
                    let participants = spec.participants.clone();
                    WindowState::Sequential {
                        spec,
                        current_index: if participants.is_empty() { 0 } else { 0 },
                    }
                }
                WindowMode::SimultaneousSealed => WindowState::SimultaneousSealed {
                    spec,
                    submitted: Vec::new(),
                },
                WindowMode::Reaction => WindowState::Reaction {
                    remaining: spec.participants.clone(),
                    spec,
                },
            };
            self.windows.insert(id.clone(), state);
            self.order.push(id);
        }
    }

    /// Apply window changes from a transition output.
    pub fn apply_changes(&mut self, changes: Vec<ActionWindowChange>) {
        for change in changes {
            match change.change {
                WindowChangeKind::Open => {
                    // A new window was opened — will be populated by
                    // the cartridge's window declaration on next init
                }
                WindowChangeKind::Close => {
                    self.windows.remove(&change.window_id);
                    self.order.retain(|id| id != &change.window_id);
                }
                WindowChangeKind::Update(_) => {
                    // Parameters updated — the engine re-reads the
                    // cartridge windows on the next transition init
                }
            }
        }
    }

    /// Get the currently active window for a participant.
    /// Returns None if the participant has no active window.
    pub fn active_window_for(&self, participant: &ParticipantId) -> Option<&ActionWindow> {
        for window_id in &self.order {
            let state = self.windows.get(window_id)?;
            let spec = state.spec();

            if !spec.allows_participant(participant) {
                continue;
            }

            match state {
                WindowState::Sequential { current_index, .. } => {
                    // The participant can act only if it's their turn
                    if let Some(current) = spec.participants.get(*current_index) {
                        if current == participant {
                            return Some(spec);
                        }
                    }
                }
                WindowState::SimultaneousSealed { submitted, .. } => {
                    // Any allowed participant who hasn't submitted yet can act
                    if !submitted.contains(participant) {
                        return Some(spec);
                    }
                }
                WindowState::Reaction { remaining, .. } => {
                    if remaining.contains(participant) {
                        return Some(spec);
                    }
                }
            }
        }
        None
    }

    /// Record that a participant has acted in a window.
    /// Returns true if the action was accepted, false if invalid.
    pub fn record_action(
        &mut self,
        window_id: &ActionWindowId,
        participant: &ParticipantId,
    ) -> bool {
        let state = match self.windows.get_mut(window_id) {
            Some(s) => s,
            None => return false,
        };

        match state {
            WindowState::Sequential {
                spec,
                current_index,
            } => {
                // Check it's this participant's turn
                if spec.participants.get(*current_index) != Some(participant) {
                    return false;
                }
                // Advance to next participant; close window when all have acted
                if *current_index + 1 < spec.participants.len() {
                    *current_index += 1;
                } else {
                    *current_index = spec.participants.len(); // past end = resolved
                }
                true
            }
            WindowState::SimultaneousSealed { submitted, .. } => {
                if submitted.contains(participant) {
                    return false; // Already submitted
                }
                submitted.push(participant.clone());
                true
            }
            WindowState::Reaction { remaining, .. } => {
                let pos = remaining.iter().position(|p| p == participant);
                match pos {
                    Some(idx) => {
                        remaining.remove(idx);
                        true
                    }
                    None => false,
                }
            }
        }
    }

    /// Check if a window is fully resolved (all participants have acted).
    #[allow(dead_code)]
    pub fn is_window_resolved(&self, window_id: &ActionWindowId) -> bool {
        let state = match self.windows.get(window_id) {
            Some(s) => s,
            None => return true, // window doesn't exist = resolved
        };

        match state {
            WindowState::Sequential {
                spec,
                current_index,
            } => *current_index >= spec.participants.len(),
            WindowState::SimultaneousSealed { spec, submitted } => {
                submitted.len() >= spec.participants.len()
            }
            WindowState::Reaction { remaining, .. } => remaining.is_empty(),
        }
    }

    /// Returns true if there are no open windows (activity can proceed to next phase).
    pub fn is_idle(&self) -> bool {
        self.windows.is_empty()
    }

    /// Number of currently active windows.
    pub fn active_count(&self) -> usize {
        self.windows.len()
    }
}

impl Default for ActionWindowManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::ActionWindow;

    fn make_window(id: &str, mode: WindowMode, participants: Vec<&str>) -> ActionWindow {
        ActionWindow::new(
            id,
            mode,
            participants.into_iter().map(ParticipantId::new).collect(),
            vec!["any".into()],
        )
    }

    #[test]
    fn sequential_window_advances_turn() {
        let mut mgr = ActionWindowManager::new();
        mgr.initialize(vec![make_window(
            "w1",
            WindowMode::Sequential,
            vec!["a", "b", "c"],
        )]);

        let a = ParticipantId::new("a");
        let b = ParticipantId::new("b");
        let c = ParticipantId::new("c");

        // A's turn
        assert!(mgr.active_window_for(&a).is_some());
        assert!(mgr.active_window_for(&b).is_none());
        assert!(mgr.record_action(&ActionWindowId::new("w1"), &a));

        // B's turn
        assert!(mgr.active_window_for(&a).is_none());
        assert!(mgr.active_window_for(&b).is_some());
        assert!(mgr.record_action(&ActionWindowId::new("w1"), &b));

        // C's turn
        assert!(mgr.active_window_for(&c).is_some());
        assert!(mgr.record_action(&ActionWindowId::new("w1"), &c));

        assert!(mgr.is_window_resolved(&ActionWindowId::new("w1")));
    }

    #[test]
    fn simultaneous_sealed_collects_submissions() {
        let mut mgr = ActionWindowManager::new();
        mgr.initialize(vec![make_window(
            "w1",
            WindowMode::SimultaneousSealed,
            vec!["a", "b"],
        )]);

        let a = ParticipantId::new("a");
        let b = ParticipantId::new("b");

        // Both can act
        assert!(mgr.active_window_for(&a).is_some());
        assert!(mgr.active_window_for(&b).is_some());

        assert!(mgr.record_action(&ActionWindowId::new("w1"), &a));
        assert!(!mgr.is_window_resolved(&ActionWindowId::new("w1"))); // b hasn't submitted

        assert!(mgr.record_action(&ActionWindowId::new("w1"), &b));
        assert!(mgr.is_window_resolved(&ActionWindowId::new("w1")));
    }

    #[test]
    fn simultaneous_sealed_rejects_duplicate() {
        let mut mgr = ActionWindowManager::new();
        mgr.initialize(vec![make_window(
            "w1",
            WindowMode::SimultaneousSealed,
            vec!["a"],
        )]);

        let a = ParticipantId::new("a");
        assert!(mgr.record_action(&ActionWindowId::new("w1"), &a));
        assert!(!mgr.record_action(&ActionWindowId::new("w1"), &a)); // duplicate
    }

    #[test]
    fn reaction_window_records_actions() {
        let mut mgr = ActionWindowManager::new();
        mgr.initialize(vec![make_window(
            "w1",
            WindowMode::Reaction,
            vec!["a", "b"],
        )]);

        let a = ParticipantId::new("a");
        let b = ParticipantId::new("b");

        assert!(mgr.record_action(&ActionWindowId::new("w1"), &a));
        assert!(!mgr.is_window_resolved(&ActionWindowId::new("w1")));

        assert!(mgr.record_action(&ActionWindowId::new("w1"), &b));
        assert!(mgr.is_window_resolved(&ActionWindowId::new("w1")));
    }

    #[test]
    fn close_window_removes_it() {
        let mut mgr = ActionWindowManager::new();
        mgr.initialize(vec![make_window("w1", WindowMode::Sequential, vec!["a"])]);

        assert_eq!(mgr.active_count(), 1);
        mgr.apply_changes(vec![ActionWindowChange::new("w1", WindowChangeKind::Close)]);
        assert_eq!(mgr.active_count(), 0);
    }

    #[test]
    fn action_for_nonexistent_window_rejected() {
        let mut mgr = ActionWindowManager::new();
        assert!(!mgr.record_action(&ActionWindowId::new("ghost"), &ParticipantId::new("a")));
    }
}
