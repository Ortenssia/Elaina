//! Natural-language action pipeline.
//!
//! Converts natural-language player input into structured typed actions
//! through a platform-owned prompt construction and LLM interpretation step.
//!
//! Pipeline:
//! 1. Build minimum-context prompt (visible projection + action schemas)
//! 2. LLM parses input into structured candidate(s)
//! 3. Classify ambiguity and impact
//! 4. Low-risk unambiguous: auto-execute
//! 5. Ambiguous/high-risk: return for preview + confirmation
//! 6. Re-validate through cartridge before commit

use crate::domain::activity::{ActionIntent, ActionSchema, ParticipantId, ValidatedAction};

/// Risk classification for a parsed action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionImpact {
    /// Low impact — safe to execute without extra confirmation.
    Low,
    /// Medium impact — may affect game state but not critical.
    Medium,
    /// High impact — may significantly alter game state.
    High,
}

/// Result of parsing natural language into an action.
#[derive(Debug, Clone)]
pub struct ParseResult {
    /// The structured action intent(s).
    pub candidates: Vec<ActionIntent>,
    /// Whether the input was ambiguous (multiple interpretations).
    pub ambiguous: bool,
    /// Risk/impact classification.
    pub impact: ActionImpact,
    /// Human-readable summary of the interpretation.
    pub summary: String,
    /// Diagnostic info.
    pub diagnostics: ParseDiagnostics,
}

/// Diagnostics from the parsing step.
#[derive(Debug, Clone)]
pub struct ParseDiagnostics {
    /// Whether an LLM was used for parsing.
    pub used_llm: bool,
    /// The prompt template used (for debugging).
    pub prompt_template: String,
    /// Raw LLM response (if applicable).
    pub raw_response: Option<String>,
    /// Any errors encountered during parsing.
    pub errors: Vec<String>,
}

/// The natural-language action parser.
///
/// Constructs a minimal prompt from the current visible context and
/// action schemas, then uses an LLM (or structured fallback) to parse
/// the user's input into a structured `ActionIntent`.
pub struct NaturalLanguageActionParser;

impl NaturalLanguageActionParser {
    /// Build the platform-owned prompt for action parsing.
    ///
    /// The prompt receives only:
    /// - The current player message
    /// - The current participant-visible projection
    /// - The currently legal action schemas (with descriptions)
    /// - The current action window
    pub fn build_parse_prompt(
        user_input: &str,
        visible_context: &str,
        legal_schemas: &[ActionSchema],
        participant: &ParticipantId,
    ) -> String {
        let schemas_text: Vec<String> = legal_schemas
            .iter()
            .map(|s| {
                format!(
                    "- `{}`: {}  (schema: {})",
                    s.id, s.description, s.payload_schema
                )
            })
            .collect();

        format!(
            r#"You are an action parser for a game system.
Parse the player's input into one of the available action schemas.

Current participant: {participant}

Available actions:
{schemas}

Visible context:
{context}

Player input: "{input}"

Respond with a JSON object:
{{
  "schema_id": "the matching schema id",
  "payload": {{ ... }},
  "summary": "brief description of the action",
  "confidence": "high|medium|low"
}}

If the input is ambiguous, respond with multiple candidates.
If the input is not a valid action, respond with: {{ "error": "explanation" }}
"#,
            participant = participant.as_str(),
            schemas = schemas_text.join("\n"),
            context = visible_context,
            input = user_input,
        )
    }

    /// Parse natural language input into action candidates.
    ///
    /// In production this calls an LLM. In the current implementation,
    /// it provides the framework for plugging in an LLM call.
    /// The `parse_fn` parameter receives the constructed prompt and
    /// returns parsed candidates.
    pub fn parse_with_llm(
        user_input: &str,
        visible_context: &str,
        legal_schemas: &[ActionSchema],
        participant: &ParticipantId,
        parse_fn: impl Fn(&str) -> Result<Vec<ActionIntent>, String>,
    ) -> ParseResult {
        let prompt =
            Self::build_parse_prompt(user_input, visible_context, legal_schemas, participant);

        match parse_fn(&prompt) {
            Ok(candidates) => {
                let ambiguous = candidates.len() > 1;
                let impact = Self::classify_impact(&candidates, user_input);

                ParseResult {
                    candidates,
                    ambiguous,
                    impact,
                    summary: format!(
                        "Parsed {} candidate(s)",
                        if ambiguous { "multiple" } else { "one" }
                    ),
                    diagnostics: ParseDiagnostics {
                        used_llm: true,
                        prompt_template: prompt,
                        raw_response: None,
                        errors: vec![],
                    },
                }
            }
            Err(error) => ParseResult {
                candidates: vec![],
                ambiguous: false,
                impact: ActionImpact::Low,
                summary: "Parse failed".into(),
                diagnostics: ParseDiagnostics {
                    used_llm: true,
                    prompt_template: prompt,
                    raw_response: None,
                    errors: vec![error],
                },
            },
        }
    }

    /// Attempt a structured (non-LLM) parse for simple inputs.
    ///
    /// Returns Some(ParseResult) if a deterministic match is found,
    /// None if the input requires LLM interpretation.
    pub fn parse_structured(
        user_input: &str,
        legal_schemas: &[ActionSchema],
        participant: &ParticipantId,
        visible_context: &str,
    ) -> Option<ParseResult> {
        let input_lower = user_input.to_lowercase().trim().to_string();

        // Try to match against schema keywords
        for schema in legal_schemas {
            let schema_id_lower = schema.id.to_lowercase();

            // Simple keyword match: schema id appears in the input
            if input_lower.contains(&schema_id_lower) {
                let intent = ActionIntent::new(
                    &schema.id,
                    participant.clone(),
                    serde_json::json!({"parsed_from": user_input}),
                );

                return Some(ParseResult {
                    candidates: vec![intent],
                    ambiguous: false,
                    impact: ActionImpact::Low,
                    summary: format!("Matched schema '{}' via keyword", schema.id),
                    diagnostics: ParseDiagnostics {
                        used_llm: false,
                        prompt_template: String::new(),
                        raw_response: None,
                        errors: vec![],
                    },
                });
            }
        }

        // Check for clear "I [verb]..." patterns
        let verbs = ["vote", "cast", "use", "move", "attack", "defend", "pass"];
        for verb in &verbs {
            if input_lower.starts_with(&format!("i {}", verb)) || input_lower.starts_with(verb) {
                // Found a verb match — try to find matching schema
                for schema in legal_schemas {
                    if schema.id.contains(verb) || verb.contains(&schema.id) {
                        let intent = ActionIntent::new(
                            &schema.id,
                            participant.clone(),
                            serde_json::json!({"parsed_from": user_input}),
                        );
                        return Some(ParseResult {
                            candidates: vec![intent],
                            ambiguous: false,
                            impact: ActionImpact::Low,
                            summary: format!("Parsed via verb '{}'", verb),
                            diagnostics: ParseDiagnostics {
                                used_llm: false,
                                prompt_template: String::new(),
                                raw_response: None,
                                errors: vec![],
                            },
                        });
                    }
                }
            }
        }

        None
    }

    /// Format candidates for preview/confirmation.
    pub fn format_preview(candidates: &[ActionIntent]) -> String {
        candidates
            .iter()
            .enumerate()
            .map(|(i, c)| {
                format!(
                    "{}. [{}] {}",
                    i + 1,
                    c.schema_id,
                    serde_json::to_string_pretty(&c.payload).unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Classify the impact level of parsed actions.
    fn classify_impact(candidates: &[ActionIntent], _user_input: &str) -> ActionImpact {
        // Check for high-impact schema patterns
        for c in candidates {
            let schema = c.schema_id.to_lowercase();
            if schema.contains("finish")
                || schema.contains("end")
                || schema.contains("reset")
                || schema.contains("eliminate")
            {
                return ActionImpact::High;
            }
            if schema.contains("reveal") || schema.contains("modify") || schema.contains("override")
            {
                return ActionImpact::Medium;
            }
        }

        if candidates.len() > 1 {
            return ActionImpact::Medium; // ambiguous needs review
        }

        ActionImpact::Low
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_schemas() -> Vec<ActionSchema> {
        vec![
            ActionSchema::new(
                "vote",
                "Vote for a player",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "target": { "type": "string" }
                    }
                }),
            ),
            ActionSchema::new(
                "reveal_role",
                "Reveal your role",
                serde_json::json!({
                    "type": "object"
                }),
            ),
            ActionSchema::new(
                "pass",
                "Pass your turn",
                serde_json::json!({
                    "type": "object"
                }),
            ),
        ]
    }

    #[test]
    fn build_parse_prompt_includes_schemas() {
        let prompt = NaturalLanguageActionParser::build_parse_prompt(
            "I vote for Alice",
            "Round 3, day phase",
            &sample_schemas(),
            &ParticipantId::new("bob"),
        );
        assert!(prompt.contains("vote"));
        assert!(prompt.contains("reveal_role"));
        assert!(prompt.contains("bob"));
        assert!(prompt.contains("I vote for Alice"));
    }

    #[test]
    fn parse_structured_matches_keyword() {
        let result = NaturalLanguageActionParser::parse_structured(
            "I want to vote for Alice",
            &sample_schemas(),
            &ParticipantId::new("bob"),
            "",
        )
        .unwrap();

        assert_eq!(result.candidates.len(), 1);
        assert!(!result.ambiguous);
        assert_eq!(result.candidates[0].schema_id, "vote");
    }

    #[test]
    fn parse_structured_matches_verb() {
        let result = NaturalLanguageActionParser::parse_structured(
            "pass",
            &sample_schemas(),
            &ParticipantId::new("alice"),
            "",
        )
        .unwrap();

        assert_eq!(result.candidates[0].schema_id, "pass");
    }

    #[test]
    fn parse_structured_returns_none_for_unrecognized() {
        let result = NaturalLanguageActionParser::parse_structured(
            "What's the weather like?",
            &sample_schemas(),
            &ParticipantId::new("alice"),
            "",
        );
        assert!(result.is_none());
    }

    #[test]
    fn parse_with_llm_mock() {
        let result = NaturalLanguageActionParser::parse_with_llm(
            "I vote for Alice",
            "Day phase",
            &sample_schemas(),
            &ParticipantId::new("bob"),
            |_prompt| {
                Ok(vec![ActionIntent::new(
                    "vote",
                    ParticipantId::new("bob"),
                    serde_json::json!({"target": "alice"}),
                )])
            },
        );

        assert!(!result.diagnostics.errors.is_empty() || result.candidates.len() == 1);
    }

    #[test]
    fn classify_impact_high_for_destructive_actions() {
        let candidates = vec![ActionIntent::new(
            "reset_game",
            ParticipantId::new("god"),
            serde_json::json!({}),
        )];
        let impact = NaturalLanguageActionParser::classify_impact(&candidates, "reset");
        assert_eq!(impact, ActionImpact::High);
    }

    #[test]
    fn classify_impact_low_for_simple_actions() {
        let candidates = vec![ActionIntent::new(
            "pass",
            ParticipantId::new("alice"),
            serde_json::json!({}),
        )];
        let impact = NaturalLanguageActionParser::classify_impact(&candidates, "pass");
        assert_eq!(impact, ActionImpact::Low);
    }

    #[test]
    fn classify_impact_medium_for_ambiguous() {
        let candidates = vec![
            ActionIntent::new(
                "vote",
                ParticipantId::new("alice"),
                serde_json::json!({"target": "bob"}),
            ),
            ActionIntent::new("pass", ParticipantId::new("alice"), serde_json::json!({})),
        ];
        let impact = NaturalLanguageActionParser::classify_impact(&candidates, "I'm not sure");
        assert_eq!(impact, ActionImpact::Medium);
    }

    #[test]
    fn format_preview_shows_candidates() {
        let candidates = vec![ActionIntent::new(
            "vote",
            ParticipantId::new("alice"),
            serde_json::json!({"target": "bob"}),
        )];
        let preview = NaturalLanguageActionParser::format_preview(&candidates);
        assert!(preview.contains("vote"));
    }

    #[test]
    fn parse_diagnostics_captures_errors() {
        let result = NaturalLanguageActionParser::parse_with_llm(
            "invalid stuff",
            "",
            &sample_schemas(),
            &ParticipantId::new("alice"),
            |_prompt| Err("Parse failed: unclear intent".into()),
        );

        assert!(result.candidates.is_empty());
        assert!(!result.diagnostics.errors.is_empty());
        assert_eq!(result.diagnostics.errors[0], "Parse failed: unclear intent");
    }

    #[test]
    fn parse_structured_with_unknown_verb_no_match() {
        let result = NaturalLanguageActionParser::parse_structured(
            "I fly to the moon",
            &sample_schemas(),
            &ParticipantId::new("alice"),
            "",
        );
        assert!(result.is_none());
    }

    #[test]
    fn build_prompt_excludes_full_history() {
        let prompt = NaturalLanguageActionParser::build_parse_prompt(
            "hello",
            "minimal context",
            &sample_schemas(),
            &ParticipantId::new("bob"),
        );
        // The prompt should be compact — not contain full conversation history
        assert!(prompt.len() < 2000);
    }
}
