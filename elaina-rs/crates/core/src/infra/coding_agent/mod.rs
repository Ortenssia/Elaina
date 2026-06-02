//! Coding-agent infrastructure (Phase 2: adapter contract + fake adapter).
//!
//! This module owns concrete adapter implementations, local process
//! management (Phase 3+), git worktrees (Phase 4+), and logging/diff
//! collection. It depends on `interface::coding_adapter` for the trait
//! contract and `domain` for structured state where needed.

pub mod claude_code;
pub mod codex;
pub mod control;
pub mod control_daemon;
pub mod diff;
pub mod fake;
pub mod git_worktree;
pub mod mcp;
pub mod mcp_contract;
pub mod process;
pub mod restart_recovery;
pub mod tool_discovery;
