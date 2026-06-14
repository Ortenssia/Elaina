//! Frame-time and present-count metrics.

use elaina_render_protocol::event::Metrics;

/// A point-in-time metrics snapshot suitable for the protocol `Metrics` event.
pub type FrameMetrics = Metrics;

/// Accumulates frame-time samples and present counts. The host calls
/// [`MetricsAccumulator::record_frame`] once per logical tick; the core
/// reports a snapshot on demand or at a low, demand-driven cadence (never per
/// frame over IPC).
#[derive(Debug, Clone)]
pub struct MetricsAccumulator {
    frame_budget_ms: f64,
    present_count: u64,
    long_frame_count: u64,
    // Running p50/p95 estimate via a small ring of recent samples. A precise
    // percentile requires sorting all samples; the renderer keeps only a
    // bounded window to bound memory. The window is intentionally simple here;
    // Slice 5 will tighten the estimator against the measured frame budget.
    samples: [f64; Self::WINDOW],
    cursor: usize,
    filled: usize,
}

impl MetricsAccumulator {
    const WINDOW: usize = 128;

    pub fn new(frame_budget_ms: f64) -> Self {
        Self {
            frame_budget_ms,
            present_count: 0,
            long_frame_count: 0,
            samples: [0.0; Self::WINDOW],
            cursor: 0,
            filled: 0,
        }
    }

    /// Record one frame. `frame_ms` is the wall duration of the tick.
    pub fn record_frame(&mut self, frame_ms: f64) {
        self.present_count = self.present_count.saturating_add(1);
        if frame_ms > self.frame_budget_ms {
            self.long_frame_count = self.long_frame_count.saturating_add(1);
        }
        self.samples[self.cursor] = frame_ms;
        self.cursor = (self.cursor + 1) % Self::WINDOW;
        if self.filled < Self::WINDOW {
            self.filled += 1;
        }
    }

    /// Present count since the accumulator was created.
    pub fn present_count(&self) -> u64 {
        self.present_count
    }

    /// Number of frames that exceeded the budget.
    pub fn long_frame_count(&self) -> u64 {
        self.long_frame_count
    }

    /// Produce a snapshot for the protocol `Metrics` event.
    pub fn snapshot(&self) -> FrameMetrics {
        let (p50, p95) = self.percentiles();
        Metrics {
            frame_p50_ms: p50,
            frame_p95_ms: p95,
            present_count: self.present_count,
            // idle_visible_cpu_permille is filled by the host from its own
            // process sampler; the core does not sample the OS.
            idle_visible_cpu_permille: 0,
        }
    }

    fn percentiles(&self) -> (f64, f64) {
        if self.filled == 0 {
            return (0.0, 0.0);
        }
        let mut buf: Vec<f64> = self.samples[..self.filled].to_vec();
        buf.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p50 = buf[buf.len() / 2];
        let p95_idx = ((buf.len() as f64) * 0.95).ceil() as usize;
        let p95_idx = p95_idx.clamp(1, buf.len()) - 1;
        (p50, buf[p95_idx])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_present_count_and_long_frames() {
        let mut acc = MetricsAccumulator::new(16.7);
        acc.record_frame(10.0);
        acc.record_frame(20.0);
        acc.record_frame(30.0);
        assert_eq!(acc.present_count(), 3);
        assert_eq!(acc.long_frame_count(), 2);
    }

    #[test]
    fn percentiles_are_ordered() {
        let mut acc = MetricsAccumulator::new(100.0);
        for v in [5.0, 7.0, 9.0, 20.0, 50.0, 80.0, 100.0, 200.0, 300.0, 400.0] {
            acc.record_frame(v);
        }
        let snap = acc.snapshot();
        assert!(snap.frame_p50_ms <= snap.frame_p95_ms);
    }
}
