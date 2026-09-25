use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

/// Deterministic logical time for rule transitions.
///
/// Logical time is monotonically increasing per branch and is advanced by
/// the Activity runtime before each action transition. Wall-clock deadlines
/// are managed by Stardust and become rule facts only through recorded
/// timeout events — rules never access the wall clock directly.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LogicalTime(u64);

impl LogicalTime {
    pub const ZERO: LogicalTime = LogicalTime(0);

    pub fn new(value: u64) -> Self {
        Self(value)
    }

    pub fn value(self) -> u64 {
        self.0
    }

    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

impl fmt::Display for LogicalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "t={}", self.0)
    }
}

impl From<u64> for LogicalTime {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

/// A source of monotonically increasing logical time ticks.
///
/// Each `ActivityInstance` uses its own `LogicalTimeSource` to ensure
/// deterministic time ordering within the branch.
#[derive(Debug)]
pub struct LogicalTimeSource {
    current: AtomicU64,
}

impl LogicalTimeSource {
    pub fn new() -> Self {
        Self {
            current: AtomicU64::new(0),
        }
    }

    pub fn at(initial: u64) -> Self {
        Self {
            current: AtomicU64::new(initial),
        }
    }

    /// Advance the source and return the next logical time.
    pub fn tick(&self) -> LogicalTime {
        let next = self.current.fetch_add(1, Ordering::SeqCst);
        LogicalTime(next)
    }

    /// Peek at the current value without advancing.
    pub fn peek(&self) -> LogicalTime {
        LogicalTime(self.current.load(Ordering::SeqCst))
    }
}

impl Default for LogicalTimeSource {
    fn default() -> Self {
        Self::new()
    }
}

/// A typed counter for time quanta (e.g., turns, rounds, phases).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TickCount(u64);

impl TickCount {
    pub const ZERO: TickCount = TickCount(0);

    pub fn new(value: u64) -> Self {
        Self(value)
    }

    pub fn value(self) -> u64 {
        self.0
    }

    pub fn increment(self) -> Self {
        Self(self.0 + 1)
    }
}

impl fmt::Display for TickCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<u64> for TickCount {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_format() {
        assert_eq!(LogicalTime::new(7).to_string(), "t=7");
        assert_eq!(TickCount::new(42).to_string(), "42");
    }
}
