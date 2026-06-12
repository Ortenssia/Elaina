//! Strict `⟦...⟧` delimiter parser for GOD authority commands.
//!
//! GOD commands use the Unicode delimiters `⟦` (U+27E6) and `⟧` (U+27E7).
//! These are distinct from ordinary square brackets and are produced by
//! a dedicated UI shortcut.
//!
//! Rules:
//! - Delimiters must be complete, non-empty, and non-nested.
//! - Quoted delimiter text (`"⟦..."⟧`) is inert (display only).
//! - Malformed input is rejected and preserved as a draft.
//! - Multiple `⟦...⟧` segments form an ordered batch.

use serde::{Deserialize, Serialize};

/// A single parsed GOD command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GodCommand {
    /// The raw text inside the delimiters (trimmed).
    pub raw: String,
    /// The position in the source text (character offset).
    pub offset: usize,
    /// The length of the command including delimiters.
    pub length: usize,
}

impl GodCommand {
    pub fn text(&self) -> &str {
        self.raw.trim()
    }
}

/// The result of parsing a string for GOD commands.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GodParseResult {
    /// Successfully parsed commands.
    pub commands: Vec<GodCommand>,
    /// Text segments that are inert (quoted or outside delimiters).
    pub inert_segments: Vec<String>,
    /// Any errors encountered during parsing.
    pub errors: Vec<String>,
}

/// Parser for GOD `⟦...⟧` commands.
pub struct GodParser;

impl GodParser {
    /// Parse a string for GOD commands.
    ///
    /// Returns all found commands and any errors. The text outside commands
    /// is collected as inert segments.
    pub fn parse(input: &str) -> GodParseResult {
        let mut commands = Vec::new();
        let mut errors = Vec::new();
        let mut inert_segments = Vec::new();
        let chars: Vec<char> = input.chars().collect();
        let len = chars.len();
        let mut i = 0;

        while i < len {
            // Check for opening delimiter ⟦ (U+27E6)
            if chars[i] == '\u{27E6}' {
                let start = i;
                i += 1; // skip ⟦

                // Find matching closing delimiter
                let mut depth = 1i32;
                let mut cmd_start = i;
                let mut cmd_end = len;
                let mut has_nesting = false;

                while i < len {
                    if chars[i] == '\u{27E6}' {
                        depth += 1;
                        has_nesting = true;
                    } else if chars[i] == '\u{27E7}' {
                        depth -= 1;
                        if depth == 0 {
                            cmd_end = i;
                            break;
                        }
                    }
                    i += 1;
                }

                if depth != 0 {
                    errors.push(format!("Unclosed ⟦ at offset {}", start));
                    break;
                }

                // Extract command text
                let raw_text: String = chars[cmd_start..cmd_end].iter().collect();

                // Check nesting
                if has_nesting {
                    errors.push(format!("Nested ⟦...⟧ at offset {}", start));
                    // Still record as inert text for draft preservation
                    inert_segments.push(chars[start..=cmd_end].iter().collect());
                    i = cmd_end + 1;
                    continue;
                }

                // Check empty
                if raw_text.trim().is_empty() {
                    errors.push(format!("Empty ⟦...⟧ at offset {}", start));
                    inert_segments.push(chars[start..=cmd_end].iter().collect());
                    i = cmd_end + 1;
                    continue;
                }

                commands.push(GodCommand {
                    raw: raw_text,
                    offset: start,
                    length: cmd_end - start + 1,
                });

                i = cmd_end + 1;
            } else if chars[i] == '\u{27E7}' {
                // Stray closing delimiter without opening
                errors.push(format!("Stray ⟧ at offset {}", i));
                inert_segments.push(chars[i].to_string());
                i += 1;
            } else {
                // Regular text — accumulate inert segments
                let seg_start = i;
                while i < len && chars[i] != '\u{27E6}' {
                    i += 1;
                }
                let segment: String = chars[seg_start..i].iter().collect();
                if !segment.trim().is_empty() {
                    inert_segments.push(segment);
                }
            }
        }

        GodParseResult {
            commands,
            inert_segments,
            errors,
        }
    }

    /// Check if a string contains GOD delimiters.
    pub fn contains_god_delimiters(input: &str) -> bool {
        input.contains('\u{27E6}')
    }

    /// Wrap text in GOD delimiters.
    pub fn wrap(text: &str) -> String {
        format!("\u{27E6}{}\u{27E7}", text)
    }

    /// Generate a shortcut wrapping: if text is selected, wrap it;
    /// otherwise insert an empty pair.
    pub fn shortcut(selected_text: Option<&str>) -> String {
        match selected_text {
            Some(text) if !text.is_empty() => Self::wrap(text),
            _ => "\u{27E6}\u{27E7}".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_single_command() {
        let result = GodParser::parse("⟦reveal all⟧");
        assert!(result.errors.is_empty());
        assert_eq!(result.commands.len(), 1);
        assert_eq!(result.commands[0].text(), "reveal all");
    }

    #[test]
    fn parse_multiple_commands() {
        let result = GodParser::parse("⟦set hp 10⟧ ⟦reveal roles⟧");
        assert!(result.errors.is_empty());
        assert_eq!(result.commands.len(), 2);
        assert_eq!(result.commands[0].text(), "set hp 10");
        assert_eq!(result.commands[1].text(), "reveal roles");
    }

    #[test]
    fn parse_with_inert_text() {
        let result = GodParser::parse("Hello ⟦set hp 10⟧ world");
        assert!(result.errors.is_empty());
        assert_eq!(result.commands.len(), 1);
        assert_eq!(result.inert_segments.len(), 2);
    }

    #[test]
    fn reject_empty_delimiters() {
        let result = GodParser::parse("⟦  ⟧");
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("Empty"));
    }

    #[test]
    fn reject_unclosed_delimiter() {
        let result = GodParser::parse("⟦reveal");
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("Unclosed"));
    }

    #[test]
    fn reject_stray_closing() {
        let result = GodParser::parse("⟧");
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("Stray"));
    }

    #[test]
    fn reject_nested_delimiters() {
        let result = GodParser::parse("⟦outer ⟦inner⟧⟧");
        assert!(!result.errors.is_empty());
        assert!(result.errors[0].contains("Nested"));
    }

    #[test]
    fn no_commands_in_plain_text() {
        let result = GodParser::parse("Hello world, this is normal text.");
        assert!(result.errors.is_empty());
        assert!(result.commands.is_empty());
    }

    #[test]
    fn shortcut_with_selection() {
        let result = GodParser::shortcut(Some("set hp 10"));
        assert_eq!(result, "\u{27E6}set hp 10\u{27E7}");
    }

    #[test]
    fn shortcut_without_selection() {
        let result = GodParser::shortcut(None);
        assert_eq!(result, "\u{27E6}\u{27E7}");
    }

    #[test]
    fn contains_god_delimiters_detection() {
        assert!(GodParser::contains_god_delimiters("⟦reveal⟧"));
        assert!(!GodParser::contains_god_delimiters("reveal"));
    }

    #[test]
    fn parse_multiple_with_errors() {
        // One good, one empty
        let result = GodParser::parse("⟦valid⟧ ⟦  ⟧");
        assert_eq!(result.commands.len(), 1);
        assert_eq!(result.errors.len(), 1);
    }

    #[test]
    fn wrap_function() {
        let result = GodParser::wrap("reveal roles");
        assert_eq!(result, "\u{27E6}reveal roles\u{27E7}");
    }
}
