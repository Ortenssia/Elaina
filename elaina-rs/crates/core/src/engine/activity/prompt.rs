//! Governed prompt assembly engine.
//!
//! Stardust provides one governed, versioned prompt assembly engine.
//! Cartridges must not build unrestricted complete prompts independently.
//!
//! Assembly order:
//! 1. Platform security, permission, privacy, authority boundaries
//! 2. Participant-visible committed Activity facts
//! 3. Output contract and current legal ActionSchema
//! 4. Cartridge Prompt Profile
//! 5. Character core profile and selected Prompt Modules
//! 6. Character-cartridge and optional character-cartridge-role profiles
//! 7. Visible World Book matches
//! 8. Governed memory and bounded conversation context
//! 9. Current action window, explicitly referenced context, user input

use std::collections::HashSet;

use crate::domain::activity::package::{
    CharacterCartridgeProfile, CharacterCore, CharacterPackage, PromptModulePackage, PromptSlot,
    TriggerPattern, WorldBookEntry,
};
use crate::domain::activity::participant::{ParticipantId, TeamId};

/// A single assembled prompt component with metadata.
#[derive(Debug, Clone)]
pub struct PromptComponent {
    pub slot: PromptSlot,
    pub content: String,
    pub source: String,
    pub token_count: u64,
}

/// Trace entry for the prompt inspector.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PromptTraceEntry {
    pub slot: String,
    pub source: String,
    pub token_count: u64,
    pub trigger_reason: String,
    pub excluded: bool,
}

/// Lightweight assembly trace for a prompt request.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PromptAssemblyTrace {
    pub entries: Vec<PromptTraceEntry>,
    pub total_token_count: u64,
    pub assembly_hash: String,
}

/// The assembled prompt ready for LLM consumption.
#[derive(Debug, Clone)]
pub struct AssembledPrompt {
    /// Ordered components.
    pub components: Vec<PromptComponent>,
    /// Assembly trace for inspection.
    pub trace: PromptAssemblyTrace,
    /// The final assembled text.
    pub text: String,
}

/// Configuration for prompt token budgets.
#[derive(Debug, Clone)]
pub struct PromptBudget {
    /// Maximum total tokens for the assembled prompt.
    pub max_total: u64,
    /// Maximum for character/identity components (never trimmed).
    pub max_identity: u64,
    /// Maximum for World Book entries.
    pub max_world_book: u64,
    /// Maximum for memory/context.
    pub max_context: u64,
}

impl Default for PromptBudget {
    fn default() -> Self {
        Self {
            max_total: 4096,
            max_identity: 1024,
            max_world_book: 2048,
            max_context: 1024,
        }
    }
}

/// Governed, versioned prompt assembly engine.
pub struct PromptAssembler;

impl PromptAssembler {
    /// Resolve the modules enabled by one character card, preserving the
    /// card-specific ordering override without modifying shared packages.
    pub fn resolve_prompt_modules(
        character: &CharacterPackage,
        available: &[PromptModulePackage],
    ) -> Vec<PromptModulePackage> {
        let mut resolved = character
            .prompt_modules
            .iter()
            .filter(|reference| reference.enabled)
            .filter_map(|reference| {
                available
                    .iter()
                    .find(|module| {
                        module.metadata.id == reference.module_id
                            && module.metadata.version == reference.version
                    })
                    .cloned()
                    .map(|mut module| {
                        if let Some(ordering) = reference.ordering_override {
                            module.ordering = ordering;
                        }
                        module
                    })
            })
            .collect::<Vec<_>>();
        resolved.sort_by_key(|module| module.ordering);
        resolved
    }

    /// Assemble a prompt for a given participant and context.
    #[allow(clippy::too_many_arguments)]
    pub fn assemble(
        platform_policy: &str,
        activity_facts: &str,
        output_contract: &str,
        character: &CharacterCore,
        prompt_modules: &[PromptModulePackage],
        cartridge_profile: Option<&CharacterCartridgeProfile>,
        world_book_entries: &[WorldBookEntry],
        memory_context: &str,
        user_input: &str,
        participant: &ParticipantId,
        teams: &[TeamId],
        budget: &PromptBudget,
    ) -> AssembledPrompt {
        let mut components = Vec::new();
        let mut trace_entries = Vec::new();
        let mut total_tokens: u64 = 0;

        // 1. Platform policy (immutable, never trimmed)
        let policy_tokens = estimate_tokens(platform_policy);
        components.push(PromptComponent {
            slot: PromptSlot::PrePolicy,
            content: platform_policy.to_string(),
            source: "platform.policy".into(),
            token_count: policy_tokens,
        });
        trace_entries.push(PromptTraceEntry {
            slot: "pre_policy".into(),
            source: "platform.policy".into(),
            token_count: policy_tokens,
            trigger_reason: "always".into(),
            excluded: false,
        });
        total_tokens += policy_tokens;
        append_prompt_modules(
            &mut components,
            &mut trace_entries,
            &mut total_tokens,
            prompt_modules,
            PromptSlot::PrePolicy,
            budget.max_total,
        );

        // 2. Activity facts
        if !activity_facts.is_empty() {
            let facts_tokens = estimate_tokens(activity_facts);
            components.push(PromptComponent {
                slot: PromptSlot::PostPolicy,
                content: activity_facts.to_string(),
                source: "activity.facts".into(),
                token_count: facts_tokens,
            });
            trace_entries.push(PromptTraceEntry {
                slot: "post_policy".into(),
                source: "activity.facts".into(),
                token_count: facts_tokens,
                trigger_reason: "always".into(),
                excluded: false,
            });
            total_tokens += facts_tokens;
        }

        // 3. Output contract
        if !output_contract.is_empty() {
            let contract_tokens = estimate_tokens(output_contract);
            components.push(PromptComponent {
                slot: PromptSlot::PostPolicy,
                content: output_contract.to_string(),
                source: "output.contract".into(),
                token_count: contract_tokens,
            });
            total_tokens += contract_tokens;
        }
        append_prompt_modules(
            &mut components,
            &mut trace_entries,
            &mut total_tokens,
            prompt_modules,
            PromptSlot::PostPolicy,
            budget.max_total,
        );

        // 4. Character core (never trimmed)
        let character_text = format!(
            "Character: {}\nDescription: {}\nPersonality: {}\nScenario: {}",
            character.name, character.description, character.personality, character.scenario,
        );
        let char_tokens = estimate_tokens(&character_text);
        components.push(PromptComponent {
            slot: PromptSlot::PostCharacter,
            content: character_text,
            source: format!("character.{}", character.name),
            token_count: char_tokens,
        });
        trace_entries.push(PromptTraceEntry {
            slot: "post_character".into(),
            source: format!("character.{}", character.name),
            token_count: char_tokens,
            trigger_reason: "always".into(),
            excluded: false,
        });
        total_tokens += char_tokens;

        // 5. Cartridge profile
        if let Some(profile) = cartridge_profile {
            let profile_text = format!(
                "Role: {}\nStrategy: {}\n{}",
                profile.role.as_deref().unwrap_or("default"),
                profile.decision_strategy,
                profile.role_prompt.as_deref().unwrap_or(""),
            );
            let profile_tokens = estimate_tokens(&profile_text);
            if total_tokens + profile_tokens <= budget.max_identity {
                components.push(PromptComponent {
                    slot: PromptSlot::PostCharacter,
                    content: profile_text,
                    source: "cartridge.profile".into(),
                    token_count: profile_tokens,
                });
                total_tokens += profile_tokens;
            }
        }
        append_prompt_modules(
            &mut components,
            &mut trace_entries,
            &mut total_tokens,
            prompt_modules,
            PromptSlot::PostCharacter,
            budget.max_total,
        );

        // 6. World Book entries with visibility filtering
        let visible_entries: Vec<&WorldBookEntry> = world_book_entries
            .iter()
            .filter(|e| e.visibility.is_visible_to(participant, teams))
            .collect();

        let mut wb_tokens: u64 = 0;
        let mut wb_text = String::new();
        for entry in &visible_entries {
            let entry_text = format!("[{}]: {}\n", entry.key, entry.content);
            let entry_tokens = estimate_tokens(&entry_text);
            if wb_tokens + entry_tokens <= budget.max_world_book {
                wb_text.push_str(&entry_text);
                wb_tokens += entry_tokens;
                trace_entries.push(PromptTraceEntry {
                    slot: "world_book".into(),
                    source: format!("world_book.{}", entry.key),
                    token_count: entry_tokens,
                    trigger_reason: "matched".into(),
                    excluded: false,
                });
            } else {
                trace_entries.push(PromptTraceEntry {
                    slot: "world_book".into(),
                    source: format!("world_book.{}", entry.key),
                    token_count: entry_tokens,
                    trigger_reason: "budget_exceeded".into(),
                    excluded: true,
                });
            }
        }
        if !wb_text.is_empty() {
            components.push(PromptComponent {
                slot: PromptSlot::PreInput,
                content: wb_text,
                source: "world_book".into(),
                token_count: wb_tokens,
            });
            total_tokens += wb_tokens;
        }
        append_prompt_modules(
            &mut components,
            &mut trace_entries,
            &mut total_tokens,
            prompt_modules,
            PromptSlot::PreInput,
            budget.max_total,
        );

        // 7. Memory context (trimmed to budget)
        if !memory_context.is_empty() {
            let mem_tokens = estimate_tokens(memory_context);
            let context = if mem_tokens > budget.max_context {
                let ratio = budget.max_context as f64 / mem_tokens as f64;
                let trim_len = (memory_context.len() as f64 * ratio) as usize;
                let trimmed = trim_to_char_boundary(memory_context, trim_len);
                format!("{}...[trimmed]", trimmed)
            } else {
                memory_context.to_string()
            };
            let final_tokens = estimate_tokens(&context);
            components.push(PromptComponent {
                slot: PromptSlot::PreInput,
                content: context,
                source: "memory.context".into(),
                token_count: final_tokens,
            });
            trace_entries.push(PromptTraceEntry {
                slot: "pre_input".into(),
                source: "memory.context".into(),
                token_count: final_tokens,
                trigger_reason: "always".into(),
                excluded: false,
            });
            total_tokens += final_tokens;
        }

        // 8. User input (never trimmed)
        if !user_input.is_empty() {
            let input_tokens = estimate_tokens(user_input);
            components.push(PromptComponent {
                slot: PromptSlot::PostInput,
                content: user_input.to_string(),
                source: "user.input".into(),
                token_count: input_tokens,
            });
            trace_entries.push(PromptTraceEntry {
                slot: "post_input".into(),
                source: "user.input".into(),
                token_count: input_tokens,
                trigger_reason: "always".into(),
                excluded: false,
            });
            total_tokens += input_tokens;
        }
        append_prompt_modules(
            &mut components,
            &mut trace_entries,
            &mut total_tokens,
            prompt_modules,
            PromptSlot::PostInput,
            budget.max_total,
        );

        // Build final text
        let text: Vec<&str> = components.iter().map(|c| c.content.as_str()).collect();
        let text = text.join("\n\n");

        // Compute assembly hash
        let assembly_hash = {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(text.as_bytes());
            format!("{:X}", hasher.finalize())
        };

        AssembledPrompt {
            components,
            trace: PromptAssemblyTrace {
                entries: trace_entries,
                total_token_count: total_tokens,
                assembly_hash,
            },
            text,
        }
    }

    /// Match World Book entries against input text using trigger patterns.
    pub fn match_world_book<'a>(
        entries: &'a [WorldBookEntry],
        input: &str,
        participant: &ParticipantId,
        teams: &[TeamId],
        max_depth: u32,
    ) -> Vec<&'a WorldBookEntry> {
        Self::match_world_book_report(entries, input, participant, teams, max_depth).entries
    }

    /// Match the V6.0 safe trigger subset and report unsupported trigger kinds.
    pub fn match_world_book_report<'a>(
        entries: &'a [WorldBookEntry],
        input: &str,
        participant: &ParticipantId,
        teams: &[TeamId],
        max_depth: u32,
    ) -> WorldBookMatchReport<'a> {
        let mut matched = Vec::new();
        let mut unsupported_triggers = Vec::new();
        let input_lower = input.to_lowercase();

        for entry in entries {
            // Check visibility
            if !entry.visibility.is_visible_to(participant, teams) {
                continue;
            }

            // Check triggers
            let triggered = entry.triggers.iter().any(|trigger| match trigger {
                TriggerPattern::Always => true,
                TriggerPattern::Keyword(pattern) => keyword_or_regex_matches(pattern, &input_lower),
                TriggerPattern::StatePredicate(_) => {
                    unsupported_triggers.push(format!("{}:state_predicate", entry.key));
                    false
                }
                TriggerPattern::ActivityEvent(_) => {
                    unsupported_triggers.push(format!("{}:activity_event", entry.key));
                    false
                }
                TriggerPattern::Semantic(_) => {
                    unsupported_triggers.push(format!("{}:semantic", entry.key));
                    false
                }
            });

            if triggered {
                matched.push(entry);
            }
        }

        matched.sort_by(|a, b| b.priority.cmp(&a.priority));
        let mut exclusive_groups = HashSet::new();
        matched.retain(|entry| {
            entry
                .exclusive_group
                .as_ref()
                .map(|group| exclusive_groups.insert(group.clone()))
                .unwrap_or(true)
        });
        matched.truncate(max_depth as usize);
        unsupported_triggers.sort();
        unsupported_triggers.dedup();
        WorldBookMatchReport {
            entries: matched,
            unsupported_triggers,
        }
    }
}

/// Result of safe World Book matching, including unsupported trigger diagnostics.
pub struct WorldBookMatchReport<'a> {
    pub entries: Vec<&'a WorldBookEntry>,
    pub unsupported_triggers: Vec<String>,
}

fn append_prompt_modules(
    components: &mut Vec<PromptComponent>,
    trace: &mut Vec<PromptTraceEntry>,
    total_tokens: &mut u64,
    modules: &[PromptModulePackage],
    slot: PromptSlot,
    max_total: u64,
) {
    let mut selected = modules
        .iter()
        .filter(|module| module.slot == slot)
        .collect::<Vec<_>>();
    selected.sort_by_key(|module| module.ordering);
    for module in selected {
        let tokens = estimate_tokens(&module.content);
        let source = format!("prompt_module.{}", module.metadata.id.as_str());
        let excluded = total_tokens.saturating_add(tokens) > max_total;
        trace.push(PromptTraceEntry {
            slot: prompt_slot_name(&slot).into(),
            source: source.clone(),
            token_count: tokens,
            trigger_reason: "enabled_for_character".into(),
            excluded,
        });
        if !excluded {
            components.push(PromptComponent {
                slot: slot.clone(),
                content: module.content.clone(),
                source,
                token_count: tokens,
            });
            *total_tokens += tokens;
        }
    }
}

fn prompt_slot_name(slot: &PromptSlot) -> &'static str {
    match slot {
        PromptSlot::PrePolicy => "pre_policy",
        PromptSlot::PostPolicy => "post_policy",
        PromptSlot::PostCharacter => "post_character",
        PromptSlot::PreInput => "pre_input",
        PromptSlot::PostInput => "post_input",
    }
}

fn keyword_or_regex_matches(pattern: &str, input_lower: &str) -> bool {
    if let Some(regex) = pattern
        .strip_prefix('/')
        .and_then(|value| value.strip_suffix('/'))
    {
        return regex::RegexBuilder::new(regex)
            .case_insensitive(true)
            .build()
            .map(|regex| regex.is_match(input_lower))
            .unwrap_or(false);
    }
    input_lower.contains(&pattern.to_lowercase())
}

fn trim_to_char_boundary(text: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Rough token estimation (chars / 4).
fn estimate_tokens(text: &str) -> u64 {
    (text.len() as f64 / 4.0).ceil() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::package::{
        CharacterCore, CharacterPackage, ContentHash, InsertionPosition, PackageId,
        PackageMetadata, PackageVersion, PromptModulePackage, PromptModuleRef, PromptSlot,
        WorldBookEntry,
    };
    use crate::domain::activity::VisibilityScope;

    fn sample_character() -> CharacterCore {
        CharacterCore {
            name: "Elaina".into(),
            description: "A traveling witch".into(),
            personality: "Curious".into(),
            scenario: "Traveling".into(),
            first_message: "Hello".into(),
            alternate_greetings: vec![],
            tags: vec![],
            notes: "".into(),
        }
    }

    fn sample_module(
        id: &str,
        content: &str,
        slot: PromptSlot,
        ordering: i32,
    ) -> PromptModulePackage {
        PromptModulePackage {
            metadata: PackageMetadata {
                id: PackageId::new(id),
                version: PackageVersion::new("1.0.0"),
                content_hash: ContentHash::new("test"),
                signature: None,
                name: id.into(),
                description: String::new(),
                dependencies: vec![],
                created_at: "2026-01-01T00:00:00Z".into(),
            },
            content: content.into(),
            slot,
            ordering,
        }
    }

    #[test]
    fn assemble_basic_prompt() {
        let result = PromptAssembler::assemble(
            "You are a helpful assistant.",
            "Activity: werewolf game, round 3.",
            "Respond in character.",
            &sample_character(),
            &[],
            None,
            &[],
            "User likes apples.",
            "Hello!",
            &ParticipantId::new("alice"),
            &[],
            &PromptBudget::default(),
        );
        assert!(!result.text.is_empty());
        assert!(result.text.contains("Elaina"));
        assert!(result.text.contains("Hello!"));
        assert!(result.trace.entries.len() >= 4);
    }

    #[test]
    fn world_book_matching_by_keyword() {
        let entries = vec![
            WorldBookEntry {
                key: "apple".into(),
                content: "A red fruit.".into(),
                triggers: vec![TriggerPattern::Keyword("apple".into())],
                insertion_position: InsertionPosition::InContext,
                priority: 100,
                group: None,
                exclusive_group: None,
                visibility: VisibilityScope::Public,
            },
            WorldBookEntry {
                key: "banana".into(),
                content: "A yellow fruit.".into(),
                triggers: vec![TriggerPattern::Keyword("banana".into())],
                insertion_position: InsertionPosition::InContext,
                priority: 50,
                group: None,
                exclusive_group: None,
                visibility: VisibilityScope::Public,
            },
        ];

        let matched = PromptAssembler::match_world_book(
            &entries,
            "I like apples",
            &ParticipantId::new("alice"),
            &[],
            10,
        );
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].key, "apple");
    }

    #[test]
    fn world_book_visibility_filters() {
        let entries = vec![WorldBookEntry {
            key: "secret".into(),
            content: "Hidden info".into(),
            triggers: vec![TriggerPattern::Always],
            insertion_position: InsertionPosition::InContext,
            priority: 100,
            group: None,
            exclusive_group: None,
            visibility: VisibilityScope::AuthorityOnly,
        }];

        let matched = PromptAssembler::match_world_book(
            &entries,
            "anything",
            &ParticipantId::new("alice"),
            &[],
            10,
        );
        assert!(matched.is_empty());
    }

    #[test]
    fn prompt_budget_trims_memory_context() {
        let long_context = "A".repeat(5000);
        let result = PromptAssembler::assemble(
            "policy",
            "",
            "",
            &sample_character(),
            &[],
            None,
            &[],
            &long_context,
            "",
            &ParticipantId::new("alice"),
            &[],
            &PromptBudget {
                max_total: 4096,
                max_identity: 1024,
                max_world_book: 2048,
                max_context: 100, // very small budget
            },
        );
        // Memory should be trimmed or omitted
        assert!(result
            .trace
            .entries
            .iter()
            .any(|e| e.source == "memory.context"));
    }

    #[test]
    fn world_book_sorted_by_priority() {
        let entries = vec![
            WorldBookEntry {
                key: "low".into(),
                content: "Low priority".into(),
                triggers: vec![TriggerPattern::Always],
                insertion_position: InsertionPosition::InContext,
                priority: 10,
                group: None,
                exclusive_group: None,
                visibility: VisibilityScope::Public,
            },
            WorldBookEntry {
                key: "high".into(),
                content: "High priority".into(),
                triggers: vec![TriggerPattern::Always],
                insertion_position: InsertionPosition::InContext,
                priority: 100,
                group: None,
                exclusive_group: None,
                visibility: VisibilityScope::Public,
            },
        ];

        let matched = PromptAssembler::match_world_book(
            &entries,
            "test",
            &ParticipantId::new("alice"),
            &[],
            10,
        );
        assert_eq!(matched.len(), 2);
        assert_eq!(matched[0].key, "high"); // higher priority first
    }

    #[test]
    fn trace_includes_assembly_hash() {
        let result = PromptAssembler::assemble(
            "policy",
            "facts",
            "contract",
            &sample_character(),
            &[],
            None,
            &[],
            "",
            "input",
            &ParticipantId::new("alice"),
            &[],
            &PromptBudget::default(),
        );
        assert!(!result.trace.assembly_hash.is_empty());
        assert!(result.trace.total_token_count > 0);
    }

    #[test]
    fn prompt_modules_are_inserted_by_slot_and_order() {
        let modules = vec![
            sample_module("late", "LATE MODULE", PromptSlot::PostCharacter, 20),
            sample_module("early", "EARLY MODULE", PromptSlot::PostCharacter, 10),
        ];
        let result = PromptAssembler::assemble(
            "policy",
            "",
            "",
            &sample_character(),
            &modules,
            None,
            &[],
            "",
            "input",
            &ParticipantId::new("alice"),
            &[],
            &PromptBudget::default(),
        );
        assert!(
            result.text.find("EARLY MODULE").unwrap() < result.text.find("LATE MODULE").unwrap()
        );
        assert!(result
            .trace
            .entries
            .iter()
            .any(|entry| entry.source == "prompt_module.early" && !entry.excluded));
    }

    #[test]
    fn utf8_context_trimming_keeps_character_boundaries() {
        let context = "伊蕾娜".repeat(1000);
        let result = PromptAssembler::assemble(
            "policy",
            "",
            "",
            &sample_character(),
            &[],
            None,
            &[],
            &context,
            "",
            &ParticipantId::new("alice"),
            &[],
            &PromptBudget {
                max_context: 10,
                ..PromptBudget::default()
            },
        );
        assert!(result.text.contains("[trimmed]"));
    }

    #[test]
    fn world_book_safe_subset_reports_unsupported_and_honors_exclusive_groups() {
        let entries = vec![
            WorldBookEntry {
                key: "high".into(),
                content: "high".into(),
                triggers: vec![TriggerPattern::Keyword("/ap+le/".into())],
                insertion_position: InsertionPosition::InContext,
                priority: 100,
                group: None,
                exclusive_group: Some("fruit".into()),
                visibility: VisibilityScope::Public,
            },
            WorldBookEntry {
                key: "low".into(),
                content: "low".into(),
                triggers: vec![TriggerPattern::Always],
                insertion_position: InsertionPosition::InContext,
                priority: 10,
                group: None,
                exclusive_group: Some("fruit".into()),
                visibility: VisibilityScope::Public,
            },
            WorldBookEntry {
                key: "semantic".into(),
                content: "unsupported".into(),
                triggers: vec![TriggerPattern::Semantic("fruit".into())],
                insertion_position: InsertionPosition::InContext,
                priority: 200,
                group: None,
                exclusive_group: None,
                visibility: VisibilityScope::Public,
            },
        ];
        let report = PromptAssembler::match_world_book_report(
            &entries,
            "APPLE",
            &ParticipantId::new("alice"),
            &[],
            10,
        );
        assert_eq!(
            report
                .entries
                .iter()
                .map(|entry| entry.key.as_str())
                .collect::<Vec<_>>(),
            vec!["high"]
        );
        assert_eq!(report.unsupported_triggers, vec!["semantic:semantic"]);
    }

    #[test]
    fn character_cards_resolve_independent_prompt_module_settings() {
        let available = vec![
            sample_module("shared", "SHARED", PromptSlot::PostCharacter, 50),
            sample_module("other", "OTHER", PromptSlot::PostCharacter, 20),
        ];
        let character = CharacterPackage {
            metadata: available[0].metadata.clone(),
            character: sample_character(),
            prompt_modules: vec![PromptModuleRef {
                module_id: PackageId::new("shared"),
                version: PackageVersion::new("1.0.0"),
                enabled: true,
                ordering_override: Some(5),
            }],
            world_book_bindings: vec![],
        };
        let resolved = PromptAssembler::resolve_prompt_modules(&character, &available);
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].metadata.id.as_str(), "shared");
        assert_eq!(resolved[0].ordering, 5);
        assert_eq!(available[0].ordering, 50);
    }
}
