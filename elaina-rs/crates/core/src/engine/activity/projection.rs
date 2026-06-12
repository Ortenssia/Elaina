//! Participant-specific deterministic projections.
//!
//! The projection engine filters events, state, and cartridge events
//! based on what a given participant is allowed to see. Hidden
//! information is protected by backend projection, not by asking a
//! model to keep a secret.

use crate::domain::activity::{
    ActivityEvent, BranchId, CartridgeEvent, EventEnvelope, ParticipantId, TeamId, VisibilityScope,
};

/// The visible projection of an activity event for a specific participant.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ParticipantEventProjection {
    /// The original event ID.
    pub event_id: String,
    /// Sequence number.
    pub sequence: u64,
    /// The action schema that was used.
    pub schema_id: String,
    /// The actor who performed the action.
    pub actor: String,
    /// Cartridge events visible to this participant.
    pub visible_cartridge_events: Vec<CartridgeEvent>,
    /// Whether a terminal result occurred (actual value hidden if not visible).
    pub has_terminal_result: bool,
    /// The terminal result, if visible to this participant.
    pub terminal_result: Option<crate::domain::activity::TerminalResult>,
    /// Logical time of the event.
    pub logical_time: u64,
}

/// Filters activity events and state for a given participant's view.
pub struct ProjectionEngine;

impl ProjectionEngine {
    /// Build a participant-visible projection of an activity event.
    pub fn project_event(
        event: &ActivityEvent,
        participant: &ParticipantId,
        teams: &[TeamId],
    ) -> ParticipantEventProjection {
        let visible_cartridge_events: Vec<CartridgeEvent> = event
            .cartridge_events
            .iter()
            .filter(|ce| ce.visibility.is_visible_to(participant, teams))
            .cloned()
            .collect();

        let terminal_visible = event.terminal_result.as_ref().map_or(false, |tr| {
            event.visibility.is_visible_to(participant, teams)
        });

        ParticipantEventProjection {
            event_id: event.action.id.as_str().to_string(),
            sequence: event.sequence,
            schema_id: event.action.intent.schema_id.clone(),
            actor: event.action.intent.actor.as_str().to_string(),
            visible_cartridge_events,
            has_terminal_result: event.terminal_result.is_some(),
            terminal_result: if terminal_visible {
                event.terminal_result.clone()
            } else {
                None
            },
            logical_time: event.logical_time.value(),
        }
    }

    /// Filter a list of events to produce participant-visible projections.
    pub fn project_events(
        events: &[ActivityEvent],
        participant: &ParticipantId,
        teams: &[TeamId],
    ) -> Vec<ParticipantEventProjection> {
        events
            .iter()
            .map(|e| Self::project_event(e, participant, teams))
            .collect()
    }

    /// Check whether a cartridge event is visible to a participant.
    pub fn is_cartridge_event_visible(
        event: &CartridgeEvent,
        participant: &ParticipantId,
        teams: &[TeamId],
    ) -> bool {
        event.visibility.is_visible_to(participant, teams)
    }

    /// Determine whether a branch's GodModified status is visible.
    pub fn is_god_modified_visible(
        is_god_modified: bool,
        participant: &ParticipantId,
        _teams: &[TeamId],
    ) -> bool {
        // GodModified is only visible to the authority participant
        // or if explicitly marked public. For now, only authority can see it.
        let _ = participant;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::{
        ActionId, ActionIntent, ActionWindowChange, LogicalTime, ValidatedAction, VisibilityScope,
    };

    fn make_event(
        id: &str,
        visibility: VisibilityScope,
        cartridge_vis: VisibilityScope,
        has_terminal: bool,
    ) -> ActivityEvent {
        let intent = ActionIntent::new("test", "alice", serde_json::json!({}));
        let action = ValidatedAction::new(ActionId::new(id), intent, "w1", LogicalTime::new(0));
        let mut event = ActivityEvent::new(
            action,
            BranchId::new("main"),
            0,
            LogicalTime::new(0),
            visibility,
            None,
            "state_hash".into(),
            "payload_hash".into(),
        )
        .with_cartridge_events(vec![CartridgeEvent::new(
            "secret",
            serde_json::json!({"role": "wolf"}),
            cartridge_vis,
        )]);

        if has_terminal {
            event.terminal_result = Some(crate::domain::activity::TerminalResult::new(
                "done",
                "Game over",
                serde_json::json!({}),
            ));
        }
        event
    }

    #[test]
    fn public_event_visible_to_all() {
        let event = make_event(
            "e1",
            VisibilityScope::Public,
            VisibilityScope::Public,
            false,
        );
        let alice = ParticipantId::new("alice");
        let projection = ProjectionEngine::project_event(&event, &alice, &[]);

        assert_eq!(projection.actor, "alice");
        assert_eq!(projection.visible_cartridge_events.len(), 1);
    }

    #[test]
    fn authority_only_event_hides_cartridge_events() {
        let event = make_event(
            "e2",
            VisibilityScope::Public,
            VisibilityScope::AuthorityOnly,
            false,
        );
        let alice = ParticipantId::new("alice");
        let projection = ProjectionEngine::project_event(&event, &alice, &[]);

        assert_eq!(projection.visible_cartridge_events.len(), 0);
    }

    #[test]
    fn team_visible_event_only_shows_to_team_members() {
        let wolves = TeamId::new("wolves");
        let villagers = TeamId::new("villagers");
        let event = make_event(
            "e3",
            VisibilityScope::Team(wolves.clone()),
            VisibilityScope::Team(wolves.clone()),
            false,
        );

        // Wolf can see it
        let wolf = ParticipantId::new("wolf");
        let proj_wolf = ProjectionEngine::project_event(&event, &wolf, &[wolves.clone()]);
        assert_eq!(proj_wolf.visible_cartridge_events.len(), 1);

        // Villager cannot
        let villager = ParticipantId::new("villager");
        let proj_villager = ProjectionEngine::project_event(&event, &villager, &[villagers]);
        assert_eq!(proj_villager.visible_cartridge_events.len(), 0);
    }

    #[test]
    fn terminal_result_only_visible_when_event_visibility_allows() {
        // Public visibility terminal
        let event = make_event("e4", VisibilityScope::Public, VisibilityScope::Public, true);
        let alice = ParticipantId::new("alice");
        let projection = ProjectionEngine::project_event(&event, &alice, &[]);
        assert!(projection.terminal_result.is_some());

        // AuthorityOnly visibility terminal
        let event_authority = make_event(
            "e5",
            VisibilityScope::AuthorityOnly,
            VisibilityScope::AuthorityOnly,
            true,
        );
        let projection_auth = ProjectionEngine::project_event(&event_authority, &alice, &[]);
        assert!(projection_auth.terminal_result.is_none());
        assert!(projection_auth.has_terminal_result); // knows something happened
    }

    #[test]
    fn is_cartridge_event_visible_checks() {
        let alice = ParticipantId::new("alice");
        let ce_public = CartridgeEvent::new("ping", serde_json::json!({}), VisibilityScope::Public);
        let ce_secret = CartridgeEvent::new(
            "secret",
            serde_json::json!({}),
            VisibilityScope::AuthorityOnly,
        );

        assert!(ProjectionEngine::is_cartridge_event_visible(
            &ce_public,
            &alice,
            &[]
        ));
        assert!(!ProjectionEngine::is_cartridge_event_visible(
            &ce_secret,
            &alice,
            &[]
        ));
    }

    #[test]
    fn project_events_filters_multiple() {
        let alice = ParticipantId::new("alice");
        let events = vec![
            make_event(
                "e1",
                VisibilityScope::Public,
                VisibilityScope::Public,
                false,
            ),
            make_event(
                "e2",
                VisibilityScope::Public,
                VisibilityScope::AuthorityOnly,
                false,
            ),
        ];

        let projections = ProjectionEngine::project_events(&events, &alice, &[]);
        assert_eq!(projections.len(), 2);
        assert_eq!(projections[0].visible_cartridge_events.len(), 1);
        assert_eq!(projections[1].visible_cartridge_events.len(), 0);
    }
}
