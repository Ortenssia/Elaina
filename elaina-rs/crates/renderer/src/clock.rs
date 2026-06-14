//! Animation and frame clock.
//!
//! The clock is a monotonic source the frame scheduler and animation systems
//! consult. It does not sleep or busy-spin; the host decides when to call
//! [`RendererCore::tick`](crate::RendererCore::tick) using the platform event
//! loop's wait/deadline behavior.

use std::time::Instant;

/// A monotonic clock instant. Opaque wrapper over `std::time::Instant` so the
/// core never depends on a particular wall-clock source.
#[derive(Debug, Clone, Copy)]
pub struct ClockInstant(Instant);

/// The renderer clock. Records the start instant and the instant of the most
/// recent tick so per-tick deltas are cheap.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    start: Instant,
    last_tick: Instant,
}

impl Clock {
    /// Start a clock at the current monotonic instant.
    pub fn start() -> Self {
        let now = Instant::now();
        Self {
            start: now,
            last_tick: now,
        }
    }

    /// Return the current instant without advancing the last-tick marker.
    pub fn now(&self) -> ClockInstant {
        ClockInstant(Instant::now())
    }

    /// Milliseconds elapsed since the clock started.
    pub fn elapsed_ms(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    /// Return the milliseconds elapsed since the previous tick and advance the
    /// last-tick marker. The first call returns the time since `start`.
    pub fn tick_delta_ms(&mut self, at: ClockInstant) -> f64 {
        let delta = at.0.saturating_duration_since(self.last_tick);
        self.last_tick = at.0;
        delta.as_secs_f64() * 1000.0
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::start()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn tick_delta_is_non_negative_and_monotonic() {
        let mut clock = Clock::start();
        sleep(Duration::from_millis(2));
        let d1 = clock.tick_delta_ms(clock.now());
        sleep(Duration::from_millis(2));
        let d2 = clock.tick_delta_ms(clock.now());
        assert!(d1 >= 0.0);
        assert!(d2 >= 0.0);
        assert!(clock.elapsed_ms() >= d1 + d2);
    }
}
