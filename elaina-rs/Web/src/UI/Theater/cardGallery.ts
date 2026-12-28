import { convertFileSrc } from "@tauri-apps/api/core";
import type {
  TheaterCardGalleryScan,
  TheaterCharacterCard,
  TheaterSession,
  TheaterTurn,
} from "../../Service/theaterApi";
import {
  extractJsBaseUrlConstants,
  extractScriptCgGalleryFromCard,
  getActiveScriptCgGallery,
  resolveScriptCgTag,
  sanitizeCardImageUrl,
  type ScriptCgGalleryIndex,
} from "./scriptCgGallery";

export type CardGalleryItemSource =
  | "local_pack"
  | "session_unlocked"
  | "card_assets"
  | "expressions";

export interface CardGalleryItem {
  id: string;
  /** Renderable image URL (may be `asset://` from `convertFileSrc`, `https://`, or `data:image/...`) */
  src: string;
  /** Original raw URL or local file path (for deduplication, tooltip, and copy) */
  rawUrl: string;
  title: string;
  source: CardGalleryItemSource;
  sourceLabel: string;
  /** Optional chapter / lorebook / regex group name */
  groupName?: string;
  /** Whether this item resolved from a local file on disk */
  isLocal: boolean;
}

// ── Active Card Local Image Pack Override Lookup (O(1) filename resolution) ──

let activeLocalByFileName = new Map<string, string>();
let activeLocalByRelPath = new Map<string, string>();
let activeLocalGalleryCardId: string | null = null;
let activeLocalGallerySandboxMap: {
  cardId: string;
  byRelPath: Record<string, string>;
  byFileName: Record<string, string>;
} | null = null;
let localGalleryVersion = 0;
const localGalleryListeners = new Set<() => void>();
let localGalleryNotifyScheduled = false;

function scheduleLocalGalleryNotify(): void {
  if (localGalleryNotifyScheduled || localGalleryListeners.size === 0) return;
  localGalleryNotifyScheduled = true;
  queueMicrotask(() => {
    localGalleryNotifyScheduled = false;
    for (const fn of localGalleryListeners) {
      try {
        fn();
      } catch {
        // ignore subscriber errors
      }
    }
  });
}

export function getActiveLocalGalleryCardId(): string | null {
  return activeLocalGalleryCardId;
}

export function getActiveLocalGallerySandboxMap() {
  return activeLocalGallerySandboxMap;
}

export function getLocalGalleryVersion(): number {
  return localGalleryVersion;
}

export function subscribeLocalGalleryChanges(listener: () => void): () => void {
  localGalleryListeners.add(listener);
  return () => {
    localGalleryListeners.delete(listener);
  };
}

function normalizeLookupKey(raw: string): string {
  try {
    return decodeURIComponent(raw).trim().replace(/^\/+/, "").toLowerCase();
  } catch {
    return raw.trim().replace(/^\/+/, "").toLowerCase();
  }
}

export function setActiveLocalGalleryFiles(scan: TheaterCardGalleryScan | null | undefined): void {
  const nextCardId = scan?.cardId ?? null;
  const hasIncomingFiles = Boolean(scan && Array.isArray(scan.files) && scan.files.length > 0);
  if (
    !hasIncomingFiles &&
    nextCardId === null &&
    activeLocalGalleryCardId === null &&
    activeLocalByFileName.size === 0 &&
    activeLocalByRelPath.size === 0 &&
    activeLocalGallerySandboxMap === null
  ) {
    return;
  }
  const byName = new Map<string, string>();
  const byRel = new Map<string, string>();
  const sandboxByRel: Record<string, string> = {};
  const sandboxByName: Record<string, string> = {};
  if (scan && Array.isArray(scan.files)) {
    for (const f of scan.files) {
      if (!f.fullPath) continue;
      const assetUrl = convertFileSrc(f.fullPath);
      const rawRel = (f.relativePath || f.fileName || "").replace(/\\/g, "/").replace(/^\/+/, "");
      const relKey = normalizeLookupKey(rawRel);
      const nameKey = normalizeLookupKey(f.fileName);
      if (relKey && !byRel.has(relKey)) {
        byRel.set(relKey, assetUrl);
        sandboxByRel[relKey] = rawRel;
      }
      if (nameKey && !byName.has(nameKey)) {
        byName.set(nameKey, assetUrl);
        sandboxByName[nameKey] = rawRel;
      }
    }
  }
  activeLocalGalleryCardId = nextCardId;
  activeLocalByRelPath = byRel;
  activeLocalByFileName = byName;
  activeLocalGallerySandboxMap =
    scan?.cardId && (Object.keys(sandboxByRel).length > 0 || Object.keys(sandboxByName).length > 0)
      ? {
          cardId: scan.cardId,
          byRelPath: sandboxByRel,
          byFileName: sandboxByName,
        }
      : null;
  localGalleryVersion += 1;
  scheduleLocalGalleryNotify();
}

/**
 * If the user bound a local image pack containing a matching filename or relative subpath,
 * returns the local `convertFileSrc(...)` URL so blocked remote hosts load instantaneously offline.
 */
export function resolveLocalGalleryOverride(rawUrl: string): string | null {
  if (!rawUrl || activeLocalByFileName.size === 0) return null;
  const trimmed = rawUrl.trim();
  if (!trimmed || trimmed.startsWith("data:") || trimmed.startsWith("asset:") || trimmed.startsWith("blob:")) {
    return null;
  }
  let pathname = trimmed;
  try {
    if (/^https?:\/\//i.test(trimmed)) {
      pathname = new URL(trimmed).pathname;
    }
  } catch {
    // keep raw path
  }
  const cleanPath = pathname.split(/[?#]/)[0].replace(/\\/g, "/");
  const normPath = normalizeLookupKey(cleanPath);
  if (activeLocalByRelPath.has(normPath)) {
    return activeLocalByRelPath.get(normPath)!;
  }
  const segs = cleanPath.split("/").filter(Boolean);
  if (segs.length >= 2) {
    const tail2 = normalizeLookupKey(`${segs[segs.length - 2]}/${segs[segs.length - 1]}`);
    if (activeLocalByRelPath.has(tail2)) {
      return activeLocalByRelPath.get(tail2)!;
    }
  }
  const baseName = segs[segs.length - 1];
  if (baseName) {
    const baseKey = normalizeLookupKey(baseName);
    if (activeLocalByFileName.has(baseKey)) {
      return activeLocalByFileName.get(baseKey)!;
    }
    // Support extensionless URLs downloaded locally with magic-sniffed extensions (e.g. `img.webp`/`img.png`).
    if (!/\.(?:png|jpe?g|webp|gif|avif)$/i.test(baseKey)) {
      for (const ext of ["webp", "png", "jpg", "jpeg", "gif", "avif"]) {
        const withExt = `${baseKey}.${ext}`;
        if (activeLocalByFileName.has(withExt)) {
          return activeLocalByFileName.get(withExt)!;
        }
      }
    }
  }
  return null;
}

export function extractImageUrlsFromText(text: string): Array<{ url: string; alt: string }> {
  if (!text) return [];
  const results: Array<{ url: string; alt: string }> = [];
  const seen = new Set<string>();
  const push = (rawUrl: string, alt: string, opts?: { requireImageExt?: boolean }) => {
    const clean = sanitizeCardImageUrl(rawUrl, opts);
    if (!clean || seen.has(clean)) return;
    seen.add(clean);
    results.push({ url: clean, alt: (alt || "").trim() });
  };

  // 1. Markdown images: ![alt](url)
  const mdRe = /!\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;
  let m: RegExpExecArray | null;
  while ((m = mdRe.exec(text)) !== null) {
    push(m[2], m[1]);
  }

  // 2. HTML <img src="..." alt="...">
  const imgTagRe = /<img\b[^>]*\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')[^>]*>/gi;
  while ((m = imgTagRe.exec(text)) !== null) {
    const url = m[1] || m[2] || "";
    const altMatch = m[0].match(/\balt\s*=\s*(?:"([^"]*)"|'([^']*)')/i);
    push(url, altMatch?.[1] || altMatch?.[2] || "");
  }

  // 3. CSS background-image / mask url(...) — strip @import/@font-face stylesheet/font imports first
  const cssWithoutImports = text.replace(/@import\s+url\([^)]*\)\s*;?/gi, "");
  const cssUrlRe = /url\(\s*['"]?((?:https?:\/\/|data:image\/)[^'")\s]+)['"]?\s*\)/gi;
  while ((m = cssUrlRe.exec(cssWithoutImports)) !== null) {
    push(m[1], "", { requireImageExt: true });
  }

  // 4. Bare HTTPS image URLs in lorebook / JSON / JS galleries
  const bareUrlRe = /https?:\/\/[^\s"'<>\\`)]+\.(?:png|jpg|jpeg|webp|gif|avif)(?:\?[^\s"'<>\\`)]*)?/gi;
  while ((m = bareUrlRe.exec(text)) !== null) {
    push(m[0], "");
  }

  // 5. Static JS base-URL constant concatenations: `BASE_URL + '/path/img.png'` or `` `${BASE_URL}/path/img.png` ``
  const baseConsts = extractJsBaseUrlConstants(text);
  const baseConstNames = Object.keys(baseConsts);
  if (baseConstNames.length > 0) {
    const staticConcatRe =
      /\b([A-Za-z_$][A-Za-z0-9_$]*)\s*\+\s*(['"`])([^'"`\r\n+$]{1,180}\.(?:png|jpe?g|webp|gif|avif|svg)(?:\?[^'"`\r\n+$]*)?)\2/gi;
    while ((m = staticConcatRe.exec(text)) !== null) {
      const base = baseConsts[m[1]];
      if (!base) continue;
      const suffix = m[3];
      const joined =
        base.endsWith("/") && suffix.startsWith("/")
          ? `${base}${suffix.slice(1)}`
          : !base.endsWith("/") && !suffix.startsWith("/")
            ? `${base}/${suffix}`
            : `${base}${suffix}`;
      push(joined, "");
    }
    const staticTemplateRe =
      /`\$\{([A-Za-z_$][A-Za-z0-9_$]*)\}([^`$\r\n+]{1,180}\.(?:png|jpe?g|webp|gif|avif|svg)(?:\?[^`$\r\n+]*)?)`/gi;
    while ((m = staticTemplateRe.exec(text)) !== null) {
      const base = baseConsts[m[1]];
      if (!base) continue;
      const suffix = m[2];
      const joined =
        base.endsWith("/") && suffix.startsWith("/")
          ? `${base}${suffix.slice(1)}`
          : !base.endsWith("/") && !suffix.startsWith("/")
            ? `${base}/${suffix}`
            : `${base}${suffix}`;
      push(joined, "");
    }
  }

  return results;
}

function inferImageTitle(rawUrl: string, alt?: string, fallback?: string): string {
  const cleanAlt = (alt || "").trim();
  if (cleanAlt && cleanAlt.length <= 42) return cleanAlt;
  if (rawUrl.startsWith("data:image/")) {
    return fallback || "内嵌图片";
  }
  try {
    const pathname = /^https?:\/\//i.test(rawUrl) ? new URL(rawUrl).pathname : rawUrl;
    const base = decodeURIComponent(pathname.split("/").pop() || "").replace(/\.[^.]+$/, "");
    if (base && base.length <= 36) return base;
  } catch {
    // ignore
  }
  return fallback || "插图";
}

const cardScriptCgGalleryCache = new WeakMap<
  TheaterCharacterCard,
  ScriptCgGalleryIndex | null
>();
const cardGalleryItemsCache = new WeakMap<TheaterCharacterCard, CardGalleryItem[]>();
const cardGalleryScriptCache = new WeakMap<TheaterCharacterCard, ScriptCgGalleryIndex | null>();
const turnGalleryItemsCache = new WeakMap<TheaterTurn, CardGalleryItem[]>();
const turnGalleryMetaCache = new WeakMap<
  TheaterTurn,
  {
    chapterNo: number;
    scriptGallery: ScriptCgGalleryIndex | null;
    rawLen: number;
    beatsCount: number;
    cgPath: string | null | undefined;
    inlineSig: string;
  }
>();

function resolveCardScriptCgGallery(
  card: TheaterCharacterCard | null | undefined,
  provided?: ScriptCgGalleryIndex | null,
): ScriptCgGalleryIndex | null {
  if (provided !== undefined) return provided;
  if (!card) return null;
  if (cardScriptCgGalleryCache.has(card)) {
    return cardScriptCgGalleryCache.get(card) ?? null;
  }
  const active = getActiveScriptCgGallery();
  const resolved =
    active && active.cardId === card.id ? active : extractScriptCgGalleryFromCard(card);
  cardScriptCgGalleryCache.set(card, resolved);
  return resolved;
}

function getTurnInlineIllustrationsSig(turn: TheaterTurn): string {
  const ills = turn.inlineIllustrations;
  if (!ills || ills.length === 0) return "";
  let sig = "";
  for (let i = 0; i < ills.length; i++) {
    const ill = ills[i];
    if (ill.status === "ready" && ill.imagePath) {
      sig += `${ill.id}:${ill.imagePath}|`;
    }
  }
  return sig;
}

function getCachedTurnGalleryItems(
  turn: TheaterTurn,
  chapterNo: number,
  scriptGallery: ScriptCgGalleryIndex | null,
): CardGalleryItem[] {
  const rawLen = turn.rawOutput?.length ?? 0;
  const beatsCount = turn.beats.length;
  const cgPath = turn.cgPath;
  const inlineSig = getTurnInlineIllustrationsSig(turn);
  const prevMeta = turnGalleryMetaCache.get(turn);
  const prevItems = turnGalleryItemsCache.get(turn);
  if (
    prevItems &&
    prevMeta &&
    prevMeta.chapterNo === chapterNo &&
    prevMeta.scriptGallery === scriptGallery &&
    prevMeta.rawLen === rawLen &&
    prevMeta.beatsCount === beatsCount &&
    prevMeta.cgPath === cgPath &&
    prevMeta.inlineSig === inlineSig
  ) {
    return prevItems;
  }

  const out: CardGalleryItem[] = [];
  if (turn.cgPath) {
    out.push({
      id: `cg_${turn.id}`,
      src: convertFileSrc(turn.cgPath),
      rawUrl: turn.cgPath,
      title: `第 ${chapterNo} 幕 · 剧情插画`,
      source: "session_unlocked",
      sourceLabel: "本篇已出现",
      groupName: `CAPUT ${chapterNo}`,
      isLocal: true,
    });
  }
  for (const ill of turn.inlineIllustrations ?? []) {
    if (!ill.imagePath || ill.status !== "ready") continue;
    out.push({
      id: `inline_ill_${turn.id}_${ill.id}`,
      src: convertFileSrc(ill.imagePath),
      rawUrl: ill.imagePath,
      title: ill.title?.trim() || `第 ${chapterNo} 幕 · 段落插画`,
      source: "session_unlocked",
      sourceLabel: "本篇已出现",
      groupName: `CAPUT ${chapterNo}`,
      isLocal: true,
    });
  }
  const turnText =
    turn.rawOutput || turn.beats.map((b) => b.displayText).join("\n\n");
  const imgs = extractImageUrlsFromText(turnText);
  for (let i = 0; i < imgs.length; i++) {
    out.push({
      id: `sess_${turn.id}_${i}`,
      src: imgs[i].url,
      rawUrl: imgs[i].url,
      title: inferImageTitle(imgs[i].url, imgs[i].alt, `第 ${chapterNo} 幕插图`),
      source: "session_unlocked",
      sourceLabel: "本篇已出现",
      groupName: `CAPUT ${chapterNo}`,
      isLocal: false,
    });
  }
  if (scriptGallery && /\[cg:/i.test(turnText)) {
    const cgRe = /\[cg:([^\]\r\n]+)\]/gi;
    let cgMatch: RegExpExecArray | null;
    let cgIdx = 0;
    while ((cgMatch = cgRe.exec(turnText)) !== null) {
      const resolved = resolveScriptCgTag(cgMatch[1], scriptGallery);
      if (!resolved) continue;
      for (const url of resolved.urls) {
        cgIdx += 1;
        out.push({
          id: `sess_cg_${turn.id}_${cgIdx}`,
          src: url,
          rawUrl: url,
          title: resolved.note
            ? `${resolved.displayName} · ${resolved.poseKey} — ${resolved.note}`
            : `${resolved.displayName} · ${resolved.poseKey}`,
          source: "session_unlocked",
          sourceLabel: "本篇已出现",
          groupName: `CAPUT ${chapterNo}`,
          isLocal: false,
        });
      }
    }
  }

  turnGalleryItemsCache.set(turn, out);
  turnGalleryMetaCache.set(turn, {
    chapterNo,
    scriptGallery,
    rawLen,
    beatsCount,
    cgPath,
    inlineSig,
  });
  return out;
}

function getCachedCardGalleryItems(
  card: TheaterCharacterCard,
  scriptGallery: ScriptCgGalleryIndex | null,
): CardGalleryItem[] {
  const cached = cardGalleryItemsCache.get(card);
  if (cached && cardGalleryScriptCache.get(card) === scriptGallery) return cached;

  const out: CardGalleryItem[] = [];
  if (card.avatarPath) {
    out.push({
      id: `expr_avatar_${card.id}`,
      src: convertFileSrc(card.avatarPath),
      rawUrl: card.avatarPath,
      title: `${card.name} · 封面立绘`,
      source: "expressions",
      sourceLabel: "角色立绘",
      groupName: "角色封面",
      isLocal: true,
    });
  }
  for (const [emotion, path] of Object.entries(card.expressionSprites ?? {})) {
    if (!path) continue;
    out.push({
      id: `expr_${emotion}`,
      src: convertFileSrc(path),
      rawUrl: path,
      title: `表情差分 · ${emotion}`,
      source: "expressions",
      sourceLabel: "角色立绘",
      groupName: "表情差分",
      isLocal: true,
    });
  }

  const seenCardUrls = new Set<string>();
  const addCardAsset = (rawUrl: string, alt: string, groupName: string) => {
    const url = sanitizeCardImageUrl(rawUrl);
    if (!url || seenCardUrls.has(url)) return;
    seenCardUrls.add(url);
    out.push({
      id: `asset_${seenCardUrls.size}`,
      src: url,
      rawUrl: url,
      title: inferImageTitle(url, alt, groupName),
      source: "card_assets",
      sourceLabel: "卡内图源",
      groupName,
      isLocal: false,
    });
  };

  if (scriptGallery) {
    for (const asset of scriptGallery.allAssets) {
      const title = asset.label
        ? `${asset.charName} · ${asset.label}`
        : `${asset.charName} · ${asset.poseName} #${asset.index + 1}`;
      addCardAsset(asset.url, title, `${asset.charName} · ${asset.poseName}`);
    }
  }
  for (const entry of card.lorebook ?? []) {
    if (!entry.content) continue;
    const gName = entry.name?.trim() || "世界书图源";
    for (const hit of extractImageUrlsFromText(entry.content)) {
      addCardAsset(hit.url, hit.alt, gName);
    }
  }
  for (const rx of card.regexScripts ?? []) {
    if (!rx.replaceString) continue;
    const gName = rx.name?.trim() || "正则插图";
    for (const hit of extractImageUrlsFromText(rx.replaceString)) {
      addCardAsset(hit.url, hit.alt, gName);
    }
  }
  for (const [idx, greet] of [card.firstMes, ...(card.alternateGreetings ?? [])].entries()) {
    if (!greet) continue;
    for (const hit of extractImageUrlsFromText(greet)) {
      addCardAsset(hit.url, hit.alt, `开场白 #${idx + 1}`);
    }
  }

  cardGalleryItemsCache.set(card, out);
  cardGalleryScriptCache.set(card, scriptGallery);
  return out;
}

export function collectCardGalleryItems(params: {
  card: TheaterCharacterCard | null | undefined;
  session: TheaterSession | null | undefined;
  localScan: TheaterCardGalleryScan | null | undefined;
  scriptGallery?: ScriptCgGalleryIndex | null;
}): CardGalleryItem[] {
  const { card, session, localScan } = params;
  const items: CardGalleryItem[] = [];
  const seenKey = new Set<string>();
  const scriptGallery = resolveCardScriptCgGallery(card, params.scriptGallery);
  const hasLocalOverrides = activeLocalByFileName.size > 0;

  const pushItem = (item: CardGalleryItem) => {
    const dedup = `${item.source}:${item.rawUrl}`;
    if (seenKey.has(dedup)) return;
    seenKey.add(dedup);
    if (!item.isLocal && hasLocalOverrides) {
      const localOverride = resolveLocalGalleryOverride(item.rawUrl);
      if (localOverride) {
        items.push({ ...item, src: localOverride, isLocal: true });
        return;
      }
    }
    items.push(item);
  };

  // 1. Local Image Pack files
  if (localScan && Array.isArray(localScan.files)) {
    for (let i = 0; i < localScan.files.length; i++) {
      const f = localScan.files[i];
      const src = convertFileSrc(f.fullPath);
      const group = f.relativePath.includes("/")
        ? f.relativePath.split("/").slice(0, -1).join("/")
        : "本地图包";
      pushItem({
        id: `local_${i}_${f.relativePath}`,
        src,
        rawUrl: f.fullPath,
        title: f.fileName.replace(/\.[^.]+$/, ""),
        source: "local_pack",
        sourceLabel: "本地图包",
        groupName: group,
        isLocal: true,
      });
    }
  }

  // 2. Session-unlocked images (cached per TheaterTurn in WeakMap)
  if (session) {
    let chapterNo = 0;
    for (const turn of session.turns) {
      if (turn.role !== "stage") continue;
      chapterNo += 1;
      const turnItems = getCachedTurnGalleryItems(turn, chapterNo, scriptGallery);
      for (let i = 0; i < turnItems.length; i++) {
        pushItem(turnItems[i]);
      }
    }
  }

  // 3 & 4. Character card expressions, avatar & embedded assets (cached per TheaterCharacterCard in WeakMap)
  if (card) {
    const cardItems = getCachedCardGalleryItems(card, scriptGallery);
    for (let i = 0; i < cardItems.length; i++) {
      pushItem(cardItems[i]);
    }
  }

  return items;
}

export const LIGHTBOX_OPEN_EVENT = "elaina-theater-open-lightbox";
export const GALLERY_AUTO_CACHE_EVENT = "elaina-theater-auto-cache-image";
const GALLERY_AUTO_CACHE_STORAGE_KEY = "elaina_theater_gallery_auto_cache_v1";

export function isGalleryAutoCacheEnabled(): boolean {
  if (typeof window === "undefined") return false;
  try {
    return window.localStorage.getItem(GALLERY_AUTO_CACHE_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export function setGalleryAutoCacheEnabled(enabled: boolean): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(GALLERY_AUTO_CACHE_STORAGE_KEY, enabled ? "1" : "0");
  } catch {
    // ignore
  }
}

export function dispatchOpenTheaterLightbox(detail: {
  src: string;
  rawUrl?: string;
  title?: string;
  gallery?: Array<{ src: string; rawUrl?: string; title?: string }>;
}): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(new CustomEvent(LIGHTBOX_OPEN_EVENT, { detail }));
}

export function dispatchAutoCacheGalleryImage(url: string): void {
  if (typeof window === "undefined") return;
  if (!/^https?:\/\//i.test(url)) return;
  if (resolveLocalGalleryOverride(url)) return;
  window.dispatchEvent(new CustomEvent(GALLERY_AUTO_CACHE_EVENT, { detail: { url } }));
}
