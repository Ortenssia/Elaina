export type AudioSurfaceOwner = "companion" | "stardust";

const AUDIO_SURFACE_LEASE_KEY = "elaina.audio-surface-lease.v1";
const AUDIO_SURFACE_LEASE_EVENT = "elaina-audio-surface-lease";
const AUDIO_SURFACE_LEASE_CHANNEL = "elaina-audio-surface-lease-v1";
const STARDUST_AUDIO_GRANT_KEY = "elaina.stardust-audio-grant.v1";
const STARDUST_AUDIO_GRANT_EVENT = "elaina-stardust-audio-grant";
const STARDUST_AUDIO_GRANT_CHANNEL = "elaina-stardust-audio-grant-v1";
const AUDIO_SURFACE_LEASE_TTL_MS = 15_000;
const AUDIO_SURFACE_LEASE_HEARTBEAT_MS = 5_000;
const AUDIO_SURFACE_LEASE_MAX_FUTURE_MS =
  AUDIO_SURFACE_LEASE_TTL_MS + AUDIO_SURFACE_LEASE_HEARTBEAT_MS;
let localLeaseValue: string | null = null;
let localStardustGrantValue: string | null = null;

interface AudioLeaseRecord {
  owner: AudioSurfaceOwner;
  issuedAt: number;
  token?: string;
  expiresAt?: number;
  raw: string;
}

const parseLeaseRecord = (value: string | null): AudioLeaseRecord | null => {
  if (!value) return null;
  const companion = value.match(/^companion:(\d{1,16})$/);
  if (companion) {
    const issuedAt = Number(companion[1]);
    return Number.isSafeInteger(issuedAt)
      ? { owner: "companion", issuedAt, raw: value }
      : null;
  }
  const stardust = value.match(
    /^stardust:([A-Za-z0-9-]{16,64}):(\d{1,16}):(\d{1,16})$/,
  );
  if (!stardust) return null;
  const issuedAt = Number(stardust[2]);
  const expiresAt = Number(stardust[3]);
  if (
    !Number.isSafeInteger(issuedAt)
    || !Number.isSafeInteger(expiresAt)
    || expiresAt !== issuedAt + AUDIO_SURFACE_LEASE_TTL_MS
  ) {
    return null;
  }
  return {
    owner: "stardust",
    token: stardust[1],
    issuedAt,
    expiresAt,
    raw: value,
  };
};

const stardustLeaseParts = (value: string | null) => {
  const record = parseLeaseRecord(value);
  return record?.owner === "stardust"
    ? { token: record.token!, issuedAt: record.issuedAt, expiresAt: record.expiresAt! }
    : null;
};

const freshestLeaseValue = (...values: Array<string | null>) => {
  const latestAllowedIssue = Date.now() + AUDIO_SURFACE_LEASE_HEARTBEAT_MS;
  const records = values
    .map(parseLeaseRecord)
    .filter((record): record is AudioLeaseRecord => (
      record !== null && record.issuedAt <= latestAllowedIssue
    ));
  records.sort((left, right) => (
    left.issuedAt - right.issuedAt || left.raw.localeCompare(right.raw)
  ));
  return records.length > 0 ? records[records.length - 1].raw : null;
};

export const parseAudioSurfaceLeaseValue = (
  value: string | null,
  now: number = Date.now(),
): AudioSurfaceOwner => {
  const lease = stardustLeaseParts(value);
  return lease
    && lease.issuedAt <= now + AUDIO_SURFACE_LEASE_HEARTBEAT_MS
    && lease.expiresAt > now
    && lease.expiresAt <= now + AUDIO_SURFACE_LEASE_MAX_FUTURE_MS
    ? "stardust"
    : "companion";
};

const readPersistedLease = () => {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage.getItem(AUDIO_SURFACE_LEASE_KEY);
  } catch {
    return null;
  }
};

const readRawLease = () => {
  const value = freshestLeaseValue(readPersistedLease(), localLeaseValue);
  localLeaseValue = value;
  return value;
};

export const readAudioSurfaceOwner = (): AudioSurfaceOwner =>
  parseAudioSurfaceLeaseValue(readRawLease());

const publishLease = (value: string) => {
  if (typeof window === "undefined") return;
  localLeaseValue = value;
  try {
    window.localStorage.setItem(AUDIO_SURFACE_LEASE_KEY, value);
  } catch {
    // BroadcastChannel below still synchronizes sibling Webviews.
  }
  window.dispatchEvent(new CustomEvent(AUDIO_SURFACE_LEASE_EVENT, { detail: value }));
  if (typeof BroadcastChannel !== "undefined") {
    const channel = new BroadcastChannel(AUDIO_SURFACE_LEASE_CHANNEL);
    channel.postMessage(value);
    channel.close();
  }
};

const newLeaseToken = () => {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    const bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  }
  throw new Error("Secure Web Crypto is required for Stardust audio ownership");
};

const canonicalRouteId = /^[A-Za-z0-9._:-]{1,128}$/;

export interface StardustAudioGrantRecord {
  token: string;
  sessionId: string;
  turnId: string;
  issuedAt: number;
}

const parseStardustGrant = (value: string | null): StardustAudioGrantRecord | null => {
  if (!value || value.length > 1024) return null;
  try {
    const parsed = JSON.parse(value) as Partial<StardustAudioGrantRecord>;
    if (
      typeof parsed.token !== "string"
      || !/^[A-Za-z0-9-]{16,64}$/.test(parsed.token)
      || typeof parsed.sessionId !== "string"
      || !canonicalRouteId.test(parsed.sessionId)
      || typeof parsed.turnId !== "string"
      || !canonicalRouteId.test(parsed.turnId)
      || typeof parsed.issuedAt !== "number"
      || !Number.isSafeInteger(parsed.issuedAt)
      || parsed.issuedAt > Date.now() + AUDIO_SURFACE_LEASE_HEARTBEAT_MS
    ) {
      return null;
    }
    return parsed as StardustAudioGrantRecord;
  } catch {
    return null;
  }
};

const readStardustGrantValue = () => {
  if (typeof window === "undefined") return localStardustGrantValue;
  try {
    return window.localStorage.getItem(STARDUST_AUDIO_GRANT_KEY);
  } catch {
    return localStardustGrantValue;
  }
};

const writeStardustGrantValue = (value: string | null) => {
  localStardustGrantValue = value;
  if (typeof window === "undefined") return;
  try {
    if (value === null) window.localStorage.removeItem(STARDUST_AUDIO_GRANT_KEY);
    else window.localStorage.setItem(STARDUST_AUDIO_GRANT_KEY, value);
  } catch {
    // A missing cross-Webview grant fails closed in the single audio sink.
  }
  window.dispatchEvent(new CustomEvent(STARDUST_AUDIO_GRANT_EVENT));
  if (typeof BroadcastChannel !== "undefined") {
    const channel = new BroadcastChannel(STARDUST_AUDIO_GRANT_CHANNEL);
    channel.postMessage("changed");
    channel.close();
  }
};

export const readStardustAudioGrant = () => {
  const grant = parseStardustGrant(readStardustGrantValue());
  const lease = stardustLeaseParts(readRawLease());
  if (
    !grant
    || !lease
    || lease.token !== grant.token
    || parseAudioSurfaceLeaseValue(readRawLease()) !== "stardust"
  ) {
    return null;
  }
  return grant;
};

export const subscribeStardustAudioGrant = (
  listener: (grant: StardustAudioGrantRecord | null) => void,
) => {
  if (typeof window === "undefined") return () => undefined;
  const refresh = () => listener(readStardustAudioGrant());
  const onStorage = (event: StorageEvent) => {
    if (event.key === STARDUST_AUDIO_GRANT_KEY || event.key === AUDIO_SURFACE_LEASE_KEY) {
      refresh();
    }
  };
  const channel = typeof BroadcastChannel !== "undefined"
    ? new BroadcastChannel(STARDUST_AUDIO_GRANT_CHANNEL)
    : null;
  if (channel) channel.onmessage = refresh;
  window.addEventListener("storage", onStorage);
  window.addEventListener(STARDUST_AUDIO_GRANT_EVENT, refresh);
  refresh();
  return () => {
    window.removeEventListener("storage", onStorage);
    window.removeEventListener(STARDUST_AUDIO_GRANT_EVENT, refresh);
    channel?.close();
  };
};

const subscribeRawLease = (listener: (value: string | null) => void) => {
  if (typeof window === "undefined") return () => undefined;
  const receiveInvalidation = (candidate: string | null) => {
    const authoritative = freshestLeaseValue(
      readPersistedLease(),
      localLeaseValue,
      candidate,
    );
    localLeaseValue = authoritative;
    listener(authoritative);
  };
  const onStorage = (event: StorageEvent) => {
    if (event.key === AUDIO_SURFACE_LEASE_KEY) receiveInvalidation(event.newValue);
  };
  const onLocalLease = (event: Event) => {
    const value = (event as CustomEvent<unknown>).detail;
    if (typeof value === "string") receiveInvalidation(value);
  };
  const channel = typeof BroadcastChannel !== "undefined"
    ? new BroadcastChannel(AUDIO_SURFACE_LEASE_CHANNEL)
    : null;
  if (channel) {
    channel.onmessage = (event: MessageEvent<unknown>) => {
      if (typeof event.data === "string") receiveInvalidation(event.data);
    };
  }
  window.addEventListener("storage", onStorage);
  window.addEventListener(AUDIO_SURFACE_LEASE_EVENT, onLocalLease);
  receiveInvalidation(readRawLease());
  return () => {
    window.removeEventListener("storage", onStorage);
    window.removeEventListener(AUDIO_SURFACE_LEASE_EVENT, onLocalLease);
    channel?.close();
  };
};

export interface StardustAudioSurfaceLease {
  authorizeTurn: (sessionId: string, turnId: string) => boolean;
  clearTurn: (turnId?: string) => void;
  isOwner: () => boolean;
  subscribe: (listener: (owned: boolean) => void) => () => void;
  release: () => void;
}

/**
 * Claim the sole HTML-audio surface for the dedicated Stardust room. The returned
 * release is token-bound, so an obsolete room cannot release a newer room's
 * lease after a remount or navigation race.
 */
export const claimStardustAudioSurface = (): StardustAudioSurfaceLease => {
  const token = newLeaseToken();
  let owned = false;
  let released = false;
  let heartbeat: number | null = null;
  let expiryTimer: number | null = null;
  const listeners = new Set<(nextOwned: boolean) => void>();

  const setOwned = (nextOwned: boolean) => {
    if (owned === nextOwned) return;
    owned = nextOwned;
    for (const listener of listeners) listener(owned);
  };
  const clearTimers = () => {
    if (heartbeat !== null) window.clearInterval(heartbeat);
    if (expiryTimer !== null) window.clearTimeout(expiryTimer);
    heartbeat = null;
    expiryTimer = null;
  };
  const nextIssuedAt = () => Math.max(
    Date.now(),
    (parseLeaseRecord(readRawLease())?.issuedAt ?? 0) + 1,
  );
  const publishOwnedLease = () => {
    const issuedAt = nextIssuedAt();
    publishLease(
      `stardust:${token}:${issuedAt}:${issuedAt + AUDIO_SURFACE_LEASE_TTL_MS}`,
    );
  };
  const observeRawLease = (value: string | null) => {
    const now = Date.now();
    const lease = stardustLeaseParts(value);
    const nextOwned = !released
      && lease?.token === token
      && parseAudioSurfaceLeaseValue(value, now) === "stardust";
    setOwned(nextOwned);
    if (expiryTimer !== null) window.clearTimeout(expiryTimer);
    expiryTimer = null;
    if (nextOwned && lease) {
      expiryTimer = window.setTimeout(
        () => observeRawLease(readRawLease()),
        Math.max(1, Math.min(AUDIO_SURFACE_LEASE_TTL_MS + 1, lease.expiresAt - now + 1)),
      );
    } else if (!nextOwned && !released && lease?.token === token) {
      // A suspended Webview may miss multiple heartbeats. If no newer token
      // replaced this claimant, renew the same fenced lease instead of
      // becoming permanently silent after the wall-clock TTL expires.
      publishOwnedLease();
    } else if (!nextOwned) {
      clearTimers();
    }
  };
  const unsubscribeRaw = subscribeRawLease(observeRawLease);
  publishOwnedLease();
  heartbeat = window.setInterval(() => {
    const value = readRawLease();
    const lease = stardustLeaseParts(value);
    if (
      released
      || lease?.token !== token
      || parseAudioSurfaceLeaseValue(value) !== "stardust"
    ) {
      observeRawLease(value);
      return;
    }
    publishOwnedLease();
  }, AUDIO_SURFACE_LEASE_HEARTBEAT_MS);

  const release = () => {
    if (released) return;
    released = true;
    const currentGrant = parseStardustGrant(readStardustGrantValue());
    if (currentGrant?.token === token) writeStardustGrantValue(null);
    clearTimers();
    unsubscribeRaw();
    const stillOwnsRawLease = stardustLeaseParts(readRawLease())?.token === token;
    setOwned(false);
    if (stillOwnsRawLease) publishLease(`companion:${nextIssuedAt()}`);
  };
  const isOwner = () => {
    const value = readRawLease();
    const lease = stardustLeaseParts(value);
    const currentOwnership = !released
      && lease?.token === token
      && parseAudioSurfaceLeaseValue(value) === "stardust";
    if (owned !== currentOwnership) observeRawLease(value);
    return currentOwnership;
  };
  return {
    authorizeTurn: (sessionId, turnId) => {
      if (
        !isOwner()
        || !canonicalRouteId.test(sessionId)
        || !canonicalRouteId.test(turnId)
      ) {
        return false;
      }
      writeStardustGrantValue(JSON.stringify({
        token,
        sessionId,
        turnId,
        issuedAt: Date.now(),
      } satisfies StardustAudioGrantRecord));
      return true;
    },
    clearTurn: (turnId) => {
      const current = parseStardustGrant(readStardustGrantValue());
      if (!current || current.token !== token) return;
      if (turnId && current.turnId !== turnId) return;
      writeStardustGrantValue(null);
    },
    isOwner,
    subscribe: (listener) => {
      const currentOwnership = isOwner();
      listeners.add(listener);
      listener(currentOwnership);
      return () => listeners.delete(listener);
    },
    release,
  };
};

export const subscribeAudioSurfaceOwner = (
  listener: (owner: AudioSurfaceOwner) => void,
) => {
  if (typeof window === "undefined") return () => undefined;
  let expiryTimer: number | null = null;
  const receiveLease = (value: string | null) => {
    localLeaseValue = value;
    if (expiryTimer !== null) window.clearTimeout(expiryTimer);
    const lease = stardustLeaseParts(value);
    const now = Date.now();
    if (lease && parseAudioSurfaceLeaseValue(value, now) === "stardust") {
      expiryTimer = window.setTimeout(() => {
        expiryTimer = null;
        receiveLease(readRawLease());
      }, Math.max(1, Math.min(AUDIO_SURFACE_LEASE_TTL_MS + 1, lease.expiresAt - now + 1)));
    }
    listener(parseAudioSurfaceLeaseValue(value));
  };
  const unsubscribeRaw = subscribeRawLease(receiveLease);
  return () => {
    if (expiryTimer !== null) window.clearTimeout(expiryTimer);
    unsubscribeRaw();
  };
};
