// ── Replay Protector ────────────────────────────────────────────────────
// Deduplicates event IDs within a sliding time window to prevent
// replay attacks. Used by the connector base to ensure each webhook
// event is processed at most once.

/**
 * Sliding-window deduplication for inbound event IDs.
 * Stores event IDs with their arrival timestamps and auto-evicts
 * entries older than the configured window.
 */
export class ReplayProtector {
  /** Map of event_id → arrival timestamp (ms) */
  private seen = new Map<string, number>();

  /**
   * @param windowMs Sliding window in milliseconds (default 10 minutes).
   */
  constructor(private windowMs: number = 10 * 60 * 1000) {}

  /**
   * Check if an event ID has already been seen within the window.
   * Returns true if it's a duplicate (replay).
   */
  isDuplicate(eventId: string): boolean {
    const timestamp = this.seen.get(eventId);
    if (timestamp === undefined) return false;
    // If the entry is still in the window, it's a replay
    const age = Date.now() - timestamp;
    return age <= this.windowMs;
  }

  /**
   * Record an event ID as seen.
   */
  record(eventId: string): void {
    this.seen.set(eventId, Date.now());
  }

  /**
   * Evict entries older than the sliding window.
   * Call periodically to prevent unbounded memory growth.
   */
  cleanup(): void {
    const cutoff = Date.now() - this.windowMs;
    for (const [eventId, timestamp] of this.seen) {
      if (timestamp < cutoff) {
        this.seen.delete(eventId);
      }
    }
  }

  /** Number of entries currently tracked. */
  get size(): number {
    return this.seen.size;
  }
}
