//! Pure Memory Firewall policy between Desktop Companion Memora and RP Theater.

use super::{MemoryScope, StageSurface};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryWriteTarget {
    /// Persist into the main companion Memora repository.
    CompanionMainMemory,
    /// Persist only inside the isolated RP Theater session archive.
    TheaterSessionOnly { session_id: String },
}

/// Companion surface always writes to main memory.
/// Theater surface writes to its own session archive unless explicitly configured as
/// `CompanionShared` AND opted in by the user for memory flowback.
pub fn resolve_memory_write_target(
    surface: StageSurface,
    scope: MemoryScope,
    session_id: &str,
    explicit_flowback_opt_in: bool,
) -> MemoryWriteTarget {
    match surface {
        StageSurface::Companion => MemoryWriteTarget::CompanionMainMemory,
        StageSurface::Theater => {
            if can_flow_back_to_companion(scope, explicit_flowback_opt_in) {
                MemoryWriteTarget::CompanionMainMemory
            } else {
                MemoryWriteTarget::TheaterSessionOnly {
                    session_id: session_id.trim().to_string(),
                }
            }
        }
    }
}

/// Companion surface always reads companion memory; Theater only reads companion
/// memory when running in `CompanionShared` scope (never for `Isolated` RP cards).
pub fn can_read_companion_memory(surface: StageSurface, scope: MemoryScope) -> bool {
    match surface {
        StageSurface::Companion => true,
        StageSurface::Theater => scope == MemoryScope::CompanionShared,
    }
}

/// Flowback from a Theater story into main companion Memora requires both
/// `CompanionShared` scope and explicit user opt-in.
pub fn can_flow_back_to_companion(scope: MemoryScope, explicit_user_opt_in: bool) -> bool {
    scope == MemoryScope::CompanionShared && explicit_user_opt_in
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_theater_never_reads_or_writes_companion_memory() {
        assert!(!can_read_companion_memory(
            StageSurface::Theater,
            MemoryScope::Isolated
        ));
        assert!(!can_flow_back_to_companion(MemoryScope::Isolated, true));
        assert_eq!(
            resolve_memory_write_target(StageSurface::Theater, MemoryScope::Isolated, "rp-1", true),
            MemoryWriteTarget::TheaterSessionOnly {
                session_id: "rp-1".into()
            }
        );
    }

    #[test]
    fn shared_theater_reads_companion_memory_but_requires_opt_in_to_write_back() {
        assert!(can_read_companion_memory(
            StageSurface::Theater,
            MemoryScope::CompanionShared
        ));
        assert_eq!(
            resolve_memory_write_target(
                StageSurface::Theater,
                MemoryScope::CompanionShared,
                "rp-elaina",
                false
            ),
            MemoryWriteTarget::TheaterSessionOnly {
                session_id: "rp-elaina".into()
            }
        );
        assert_eq!(
            resolve_memory_write_target(
                StageSurface::Theater,
                MemoryScope::CompanionShared,
                "rp-elaina",
                true
            ),
            MemoryWriteTarget::CompanionMainMemory
        );
    }

    #[test]
    fn companion_surface_always_owns_main_memory() {
        assert!(can_read_companion_memory(
            StageSurface::Companion,
            MemoryScope::Isolated
        ));
        assert_eq!(
            resolve_memory_write_target(
                StageSurface::Companion,
                MemoryScope::Isolated,
                "default",
                false
            ),
            MemoryWriteTarget::CompanionMainMemory
        );
    }
}
