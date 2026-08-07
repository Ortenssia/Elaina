export interface LatestOnlySyncOptions<T> {
  keyOf: (value: T) => string;
  dispatch: (value: T) => Promise<void>;
  heartbeatMs: number;
  now?: () => number;
  onError?: (error: unknown, value: T) => void;
  retryDelaysMs?: readonly number[];
  sleep?: (delayMs: number) => Promise<void>;
}

/**
 * Serializes async state delivery while retaining only the latest value that
 * arrives during an in-flight dispatch. A successfully confirmed value is
 * suppressed until its heartbeat expires.
 */
export class LatestOnlySync<T> {
  private readonly keyOf: (value: T) => string;
  private readonly dispatch: (value: T) => Promise<void>;
  private readonly heartbeatMs: number;
  private readonly now: () => number;
  private readonly onError?: (error: unknown, value: T) => void;
  private readonly retryDelaysMs: readonly number[];
  private readonly sleep: (delayMs: number) => Promise<void>;

  private confirmedKey: string | undefined;
  private confirmedAt = Number.NEGATIVE_INFINITY;
  private active: Promise<void> | null = null;
  private desired: T | null = null;

  constructor(options: LatestOnlySyncOptions<T>) {
    if (!Number.isFinite(options.heartbeatMs) || options.heartbeatMs < 0) {
      throw new Error("heartbeatMs must be a finite non-negative number");
    }
    this.keyOf = options.keyOf;
    this.dispatch = options.dispatch;
    this.heartbeatMs = options.heartbeatMs;
    this.now = options.now ?? Date.now;
    this.onError = options.onError;
    this.retryDelaysMs = [...(options.retryDelaysMs ?? [])];
    if (
      this.retryDelaysMs.some(
        (delay) => !Number.isFinite(delay) || delay < 0,
      )
    ) {
      throw new Error(
        "retryDelaysMs must contain only finite non-negative numbers",
      );
    }
    this.sleep =
      options.sleep ??
      ((delayMs) => new Promise((resolve) => setTimeout(resolve, delayMs)));
  }

  submit(value: T): Promise<void> {
    const key = this.keyOf(value);
    if (!this.active && this.isFresh(key)) {
      return Promise.resolve();
    }

    this.desired = value;
    if (this.active) {
      return this.active;
    }

    return this.start();
  }

  private isFresh(key: string): boolean {
    const elapsed = this.now() - this.confirmedAt;
    return (
      key === this.confirmedKey &&
      elapsed >= 0 &&
      elapsed < this.heartbeatMs
    );
  }

  private start(): Promise<void> {
    const worker = Promise.resolve().then(() => this.run());
    this.active = worker;
    return worker;
  }

  private reportError(error: unknown, value: T): void {
    try {
      this.onError?.(error, value);
    } catch {
      // Logging must never break delivery or strand the latest state.
    }
  }

  private async deliver(value: T, key: string): Promise<void> {
    for (let attempt = 0; ; attempt += 1) {
      try {
        await this.dispatch(value);
        this.confirmedKey = key;
        this.confirmedAt = this.now();
        return;
      } catch (error) {
        this.reportError(error, value);
      }

      if (this.desired !== null) {
        const desiredKey = this.keyOf(this.desired);
        if (desiredKey !== key) {
          return;
        }
        this.desired = null;
      }
      if (attempt >= this.retryDelaysMs.length) {
        return;
      }

      await this.sleep(this.retryDelaysMs[attempt]);
      if (this.desired !== null) {
        const desiredKey = this.keyOf(this.desired);
        if (desiredKey !== key) {
          return;
        }
        this.desired = null;
      }
    }
  }

  private async run(): Promise<void> {
    let current: T | null = null;
    try {
      while (this.desired !== null) {
        current = this.desired;
        this.desired = null;
        const key = this.keyOf(current);
        if (this.isFresh(key)) {
          continue;
        }
        await this.deliver(current, key);
      }
    } catch (error) {
      if (current !== null) {
        this.reportError(error, current);
      }
    } finally {
      this.active = null;
      if (this.desired !== null) {
        this.start();
      }
    }
  }
}
