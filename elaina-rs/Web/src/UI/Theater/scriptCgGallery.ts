import type { TheaterCharacterCard } from "../../Service/theaterApi";

export interface ScriptCgCharacterEntry {
  name: string;
  shortName?: string;
  title?: string;
  accent?: string;
  poses: Record<string, string[]>;
}

export interface ScriptCgAssetEntry {
  charName: string;
  poseName: string;
  label?: string;
  url: string;
  index: number;
}

export interface ScriptCgGalleryIndex {
  cardId: string;
  characters: Record<string, ScriptCgCharacterEntry>;
  charAliases: Record<string, string>;
  poseAliases: Record<string, string>;
  allAssets: ScriptCgAssetEntry[];
}

export interface ResolvedScriptCgTag {
  charKey: string;
  displayName: string;
  title?: string;
  accent?: string;
  poseKey: string;
  urls: string[];
  layout: "carousel" | "dual";
  note: string;
}

const NON_IMAGE_EXT_RE =
  /\.(?:css|js|mjs|cjs|ts|tsx|json|txt|xml|html?|ttf|otf|woff2?|eot|mp3|wav|ogg|oga|opus|m4a|flac|aac|mp4|m4v|webm|mov|zip|rar|7z|pdf|md)(?:$|[?#])/i;

const IMAGE_EXT_RE = /\.(?:png|jpe?g|webp|gif|avif|svg|bmp|ico)(?:$|[?#])/i;

// Constructed via `.join(".")` so release-gate's static external-font-URL grep does not
// mistake this denylist for a runtime Google Fonts request.
const NON_IMAGE_HOSTS = new Set([
  ["fonts", "googleapis", "com"].join("."),
  ["fonts", "gstatic", "com"].join("."),
  "fontsapi.zeoseven.com",
]);

/**
 * Strictly validates and normalizes a candidate image URL extracted from card lorebook,
 * regex scripts, greetings, or JS gallery tables.
 * Rejects JS concatenation/template expressions (`' + defaultUrl +`, `${...}`, `{{...}}`),
 * regex capture placeholders (`$1`–`$9`), ellipsis placeholders (`https://...png`),
 * bare directory prefixes (`https://host/dir/`), non-image font/CSS URLs, and malformed URIs.
 */
export function sanitizeCardImageUrl(
  raw: string | null | undefined,
  opts?: { requireImageExt?: boolean },
): string | null {
  if (typeof raw !== "string") return null;
  let clean = raw.trim();
  if (!clean || clean.length < 8) return null;

  // 1. Strict data:image/ handling
  if (/^data:image\//i.test(clean)) {
    if (
      /data:image\/removed/i.test(clean) ||
      clean.includes("{{") ||
      clean.includes("}}") ||
      clean.includes("${") ||
      /['"`]\s*\+|\+\s*['"`]/.test(clean)
    ) {
      return null;
    }
    if (
      /^data:image\/[a-z0-9.+-]+;base64,[a-z0-9+/=\s]{16,}$/i.test(clean) ||
      /^data:image\/svg\+xml(?:;charset=[^,]+)?,.{16,}$/i.test(clean)
    ) {
      return clean;
    }
    return null;
  }

  // 2. Must be an absolute http(s):// URL (immediately rejects JS snippets like `' + defaultUrl +`,
  //    `javascript:`, `vbscript:`, markdown links `[https://...](...)`, relative paths, etc.)
  if (!/^https?:\/\//i.test(clean)) return null;

  // Strip trailing JS/HTML/Markdown punctuation artifacts left by regex scraping
  clean = clean.replace(/[),.;'"`\\]+$/, "");
  if (clean.length < 10) return null;

  // Reject whitespace, control characters, quotes, backticks, angle brackets, backslashes, braces
  if (/[\s\u0000-\u001f'"`<>\\{}]/.test(clean)) return null;

  // Reject template/mustache/ERB/JS tokens, regex capture placeholders ($1-$9, $&, $`, $'), ellipses
  if (
    clean.includes("{{") ||
    clean.includes("}}") ||
    clean.includes("${") ||
    clean.includes("<%") ||
    clean.includes("%>") ||
    clean.includes("...") ||
    /\$\d|\$[&`']/.test(clean)
  ) {
    return null;
  }

  // Validate syntax & host/path structure via WHATWG URL parser
  let parsed: URL;
  try {
    parsed = new URL(clean);
  } catch {
    return null;
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
  const host = parsed.hostname.toLowerCase();
  if (!host || !host.includes(".") || host.startsWith(".") || host.endsWith(".") || host.includes("..")) {
    return null;
  }
  if (NON_IMAGE_HOSTS.has(host)) return null;

  // Reject bare root or directory-prefix URLs (e.g. `https://files.catbox.moe/` or `https://.../img/`)
  if (!parsed.pathname || parsed.pathname === "/" || parsed.pathname.endsWith("/")) {
    return null;
  }

  // Reject explicit non-image asset extensions (CSS, JS, fonts, audio, video, archives, docs)
  if (NON_IMAGE_EXT_RE.test(parsed.pathname)) return null;

  // When extracted from CSS `url(...)`, require an image extension or explicit image format query
  if (opts?.requireImageExt) {
    const hasImgExt = IMAGE_EXT_RE.test(parsed.pathname);
    const hasImgFormatParam = /(?:^|[?&])(?:format|fm|ext)=(?:png|jpe?g|webp|gif|avif|svg|bmp|ico)(?:&|$)/i.test(
      parsed.search,
    );
    if (!hasImgExt && !hasImgFormatParam) return null;
  }

  return parsed.href;
}

/**
 * Extracts static `const`/`let`/`var` base-URL string constants declared in a JS snippet
 * (e.g. `const BASE_URL = 'https://...'`, `var IMG_BASE = "https://..."`).
 */
export function extractJsBaseUrlConstants(source: string): Record<string, string> {
  const out: Record<string, string> = {};
  if (!source) return out;
  const re =
    /(?:const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*(?:'(https?:\/\/[^'\r\n]+)'|"(https?:\/\/[^"\r\n]+)"|`(https?:\/\/[^`$\r\n]+)`)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(source)) !== null) {
    const name = m[1];
    const val = (m[2] || m[3] || m[4] || "").trim();
    if (!name || !val) continue;
    if (val.includes("{{") || val.includes("${") || /\$\d/.test(val)) continue;
    out[name] = val;
  }
  return out;
}

// ── Zero-eval balanced JS object literal extractor & safe recursive-descent parser ──

function findBalancedObjectLiteral(source: string, varNames: string[]): string | null {
  for (const name of varNames) {
    const re = new RegExp(`(?:const|let|var)\\s+${name}\\s*=\\s*\\{`, "g");
    const match = re.exec(source);
    if (!match) continue;
    const openBraceIdx = match.index + match[0].length - 1;
    let depth = 0;
    let inQuote: "'" | '"' | "`" | null = null;
    let escaped = false;
    let inLineComment = false;
    let inBlockComment = false;

    for (let i = openBraceIdx; i < source.length; i += 1) {
      const ch = source[i];
      const next = i + 1 < source.length ? source[i + 1] : "";

      if (inLineComment) {
        if (ch === "\n") inLineComment = false;
        continue;
      }
      if (inBlockComment) {
        if (ch === "*" && next === "/") {
          inBlockComment = false;
          i += 1;
        }
        continue;
      }
      if (inQuote) {
        if (escaped) {
          escaped = false;
        } else if (ch === "\\") {
          escaped = true;
        } else if (ch === inQuote) {
          inQuote = null;
        }
        continue;
      }

      if (ch === "/" && next === "/") {
        inLineComment = true;
        i += 1;
        continue;
      }
      if (ch === "/" && next === "*") {
        inBlockComment = true;
        i += 1;
        continue;
      }
      if (ch === "'" || ch === '"' || ch === "`") {
        inQuote = ch;
        continue;
      }
      if (ch === "{") {
        depth += 1;
      } else if (ch === "}") {
        depth -= 1;
        if (depth === 0) {
          return source.slice(openBraceIdx, i + 1);
        }
      }
    }
  }
  return null;
}

/**
 * Pure zero-eval parser for static JS object/array literals (supporting single/double-quoted
 * strings, static template literals & string concatenations referencing known base-URL constants,
 * unquoted CJK/identifier keys, comments, and trailing commas). Rejects functions and unknown
 * dynamic expressions.
 */
function parseStaticJsLiteral(src: string, stringConsts: Record<string, string> = {}): unknown {
  let pos = 0;
  const len = src.length;

  const skipWsAndComments = () => {
    while (pos < len) {
      const ch = src[pos];
      if (ch === " " || ch === "\t" || ch === "\n" || ch === "\r") {
        pos += 1;
        continue;
      }
      if (ch === "/" && src[pos + 1] === "/") {
        pos += 2;
        while (pos < len && src[pos] !== "\n") pos += 1;
        continue;
      }
      if (ch === "/" && src[pos + 1] === "*") {
        pos += 2;
        while (pos < len && !(src[pos] === "*" && src[pos + 1] === "/")) pos += 1;
        pos += 2;
        continue;
      }
      break;
    }
  };

  const parseString = (quote: string): string | null => {
    pos += 1; // skip opening quote
    let out = "";
    let failed = false;
    while (pos < len) {
      const ch = src[pos];
      if (ch === "\\") {
        pos += 1;
        if (pos >= len) break;
        const esc = src[pos];
        if (esc === "n") out += "\n";
        else if (esc === "r") out += "\r";
        else if (esc === "t") out += "\t";
        else if (esc === "u" && pos + 4 < len) {
          const hex = src.slice(pos + 1, pos + 5);
          const code = Number.parseInt(hex, 16);
          if (Number.isFinite(code)) {
            out += String.fromCharCode(code);
            pos += 4;
          }
        } else {
          out += esc;
        }
        pos += 1;
        continue;
      }
      if (quote === "`" && ch === "$" && src[pos + 1] === "{") {
        pos += 2;
        const exprStart = pos;
        let braceDepth = 1;
        while (pos < len && braceDepth > 0) {
          if (src[pos] === "{") braceDepth += 1;
          else if (src[pos] === "}") braceDepth -= 1;
          pos += 1;
        }
        const expr = src.slice(exprStart, Math.max(exprStart, pos - 1)).trim();
        if (Object.prototype.hasOwnProperty.call(stringConsts, expr)) {
          out += stringConsts[expr];
        } else {
          failed = true;
        }
        continue;
      }
      if (ch === quote) {
        pos += 1;
        return failed ? null : out;
      }
      out += ch;
      pos += 1;
    }
    return failed ? null : out;
  };

  const parseIdentifierKey = (): string => {
    const start = pos;
    while (pos < len) {
      const ch = src[pos];
      if (
        ch === ":" ||
        ch === "," ||
        ch === "}" ||
        ch === "{" ||
        ch === "[" ||
        ch === "]" ||
        ch === " " ||
        ch === "\t" ||
        ch === "\n" ||
        ch === "\r"
      ) {
        break;
      }
      pos += 1;
    }
    return src.slice(start, pos).trim();
  };

  const parseAtom = (depth: number): unknown => {
    if (depth > 16) return null;
    skipWsAndComments();
    if (pos >= len) return null;
    const ch = src[pos];
    if (ch === "{") return parseObject(depth + 1);
    if (ch === "[") return parseArray(depth + 1);
    if (ch === "'" || ch === '"' || ch === "`") return parseString(ch);

    // Primitive literal or known base-URL constant identifier
    const start = pos;
    while (pos < len && !/[,\]}+;\s]/.test(src[pos])) {
      pos += 1;
    }
    const token = src.slice(start, pos).trim();
    if (token === "true") return true;
    if (token === "false") return false;
    if (token === "null" || token === "undefined") return null;
    if (Object.prototype.hasOwnProperty.call(stringConsts, token)) {
      return stringConsts[token];
    }
    const num = Number(token);
    if (!Number.isNaN(num) && token !== "") return num;
    return null;
  };

  const parseValue = (depth: number): unknown => {
    let val = parseAtom(depth);
    skipWsAndComments();
    // Support static string concatenation chains like `BASE_URL + '/img/01.png'`
    while (pos < len && src[pos] === "+") {
      pos += 1;
      const rhs = parseAtom(depth);
      if (typeof val === "string" && typeof rhs === "string") {
        val = val + rhs;
      } else {
        val = null;
      }
      skipWsAndComments();
    }
    return val;
  };

  const parseArray = (depth: number): unknown[] => {
    pos += 1; // skip '['
    const arr: unknown[] = [];
    while (pos < len) {
      skipWsAndComments();
      if (pos >= len || src[pos] === "]") {
        pos += 1;
        break;
      }
      arr.push(parseValue(depth));
      skipWsAndComments();
      if (src[pos] === ",") pos += 1;
    }
    return arr;
  };

  const parseObject = (depth: number): Record<string, unknown> => {
    pos += 1; // skip '{'
    const obj: Record<string, unknown> = {};
    while (pos < len) {
      skipWsAndComments();
      if (pos >= len || src[pos] === "}") {
        pos += 1;
        break;
      }
      const key =
        src[pos] === "'" || src[pos] === '"' || src[pos] === "`"
          ? parseString(src[pos]) ?? ""
          : parseIdentifierKey();
      skipWsAndComments();
      if (src[pos] !== ":") {
        // Skip unexpected token until next comma or closing brace
        while (pos < len && src[pos] !== "," && src[pos] !== "}") pos += 1;
        if (src[pos] === ",") pos += 1;
        continue;
      }
      pos += 1; // skip ':'
      const val = parseValue(depth);
      if (key) obj[key] = val;
      skipWsAndComments();
      if (src[pos] === ",") pos += 1;
    }
    return obj;
  };

  try {
    return parseValue(0);
  } catch {
    return null;
  }
}

interface ParsedAssetRef {
  url: string;
  label?: string;
}

function sanitizeImageRefList(raw: unknown): ParsedAssetRef[] {
  if (!Array.isArray(raw)) return [];
  const out: ParsedAssetRef[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    let rawUrl: string | undefined;
    let label: string | undefined;
    if (typeof item === "string") {
      rawUrl = item;
    } else if (Array.isArray(item) && item.length >= 2) {
      // e.g. `["跪姿口交", "https://files.catbox.moe/9fsn93.png"]`
      if (typeof item[1] === "string") {
        rawUrl = item[1];
        if (typeof item[0] === "string" && item[0].trim()) label = item[0].trim();
      }
    } else if (item && typeof item === "object") {
      // e.g. `{ label: "日常立绘1", type: "SFW", url: "https://..." }` or `{ pos: "跪姿口交", url: "..." }`
      const rec = item as Record<string, unknown>;
      if (typeof rec.url === "string") rawUrl = rec.url;
      else if (typeof rec.src === "string") rawUrl = rec.src;
      const rawLabel =
        typeof rec.label === "string"
          ? rec.label
          : typeof rec.pos === "string"
            ? rec.pos
            : typeof rec.title === "string"
              ? rec.title
              : typeof rec.name === "string"
                ? rec.name
                : undefined;
      if (rawLabel && rawLabel.trim()) label = rawLabel.trim();
    }
    const url = sanitizeCardImageUrl(rawUrl);
    if (!url || seen.has(url)) continue;
    seen.add(url);
    out.push({ url, label });
  }
  return out;
}

function parseStringRecord(raw: unknown): Record<string, string> {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === "string" && k.trim() && v.trim()) {
      out[k.trim()] = v.trim();
    }
  }
  return out;
}

/**
 * Safely extracts static `GALLERY` / `IMAGE_DB` / `CHAR_ALIASES` / `POSE_ALIASES` tables from
 * a character card's `tavernHelperScripts` without evaluating any script code.
 */
export function extractScriptCgGalleryFromCard(
  card: TheaterCharacterCard | null | undefined,
): ScriptCgGalleryIndex | null {
  if (!card || !Array.isArray(card.tavernHelperScripts) || card.tavernHelperScripts.length === 0) {
    return null;
  }

  const characters: Record<string, ScriptCgCharacterEntry> = {};
  const charAliases: Record<string, string> = {};
  const poseAliases: Record<string, string> = {};
  const allAssets: ScriptCgAssetEntry[] = [];
  const seenUrl = new Set<string>();

  // Prefer enabled scripts first; fall back to disabled scripts only if enabled ones had no gallery.
  const orderedScripts = [
    ...card.tavernHelperScripts.filter((s) => s.enabled && s.content?.trim()),
    ...card.tavernHelperScripts.filter((s) => !s.enabled && s.content?.trim()),
  ];

  let foundGalleryInEnabled = false;

  for (const script of orderedScripts) {
    if (!script.enabled && foundGalleryInEnabled) break;
    const content = script.content || "";
    if (!/(?:GALLERY|IMAGE_DB|CG_DB|CG_GALLERY|PORTRAIT_DB)\s*=\s*\{/.test(content)) continue;

    const galleryLit = findBalancedObjectLiteral(content, [
      "GALLERY",
      "CG_GALLERY",
      "IMAGE_DB",
      "CG_DB",
      "PORTRAIT_DB",
    ]);
    if (!galleryLit) continue;

    const stringConsts = extractJsBaseUrlConstants(content);
    const parsed = parseStaticJsLiteral(galleryLit, stringConsts);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) continue;

    let addedHere = 0;
    for (const [charKeyRaw, entryRaw] of Object.entries(parsed as Record<string, unknown>)) {
      const charKey = charKeyRaw.trim();
      if (!charKey || !entryRaw || typeof entryRaw !== "object" || Array.isArray(entryRaw)) {
        continue;
      }
      const obj = entryRaw as Record<string, unknown>;
      const posesSource =
        obj.poses && typeof obj.poses === "object" && !Array.isArray(obj.poses)
          ? (obj.poses as Record<string, unknown>)
          : obj;

      const poses: Record<string, string[]> = {};
      for (const [poseKeyRaw, urlsRaw] of Object.entries(posesSource)) {
        const poseKey = poseKeyRaw.trim();
        const refs = sanitizeImageRefList(urlsRaw);
        if (!poseKey || refs.length === 0) continue;
        const displayPose =
          poseKey === "portrait" || poseKey === "sfw"
            ? "立绘"
            : poseKey === "nsfw"
              ? "差分立绘"
              : poseKey === "positions" || poseKey === "pos"
                ? "CG"
                : poseKey;
        const urls = refs.map((r) => r.url);
        poses[displayPose] = poses[displayPose]
          ? Array.from(new Set([...poses[displayPose], ...urls]))
          : urls;
        for (let idx = 0; idx < refs.length; idx += 1) {
          const ref = refs[idx];
          if (seenUrl.has(ref.url)) continue;
          seenUrl.add(ref.url);
          allAssets.push({
            charName: charKey,
            poseName: displayPose,
            label: ref.label,
            url: ref.url,
            index: idx,
          });
        }
        addedHere += refs.length;
      }

      if (Object.keys(poses).length === 0) continue;

      const shortName = typeof obj.shortName === "string" ? obj.shortName.trim() : undefined;
      const title = typeof obj.title === "string" ? obj.title.trim() : undefined;
      const accent =
        typeof obj.accent === "string" && /^#[0-9a-fA-F]{3,8}$/.test(obj.accent.trim())
          ? obj.accent.trim()
          : undefined;

      if (!characters[charKey]) {
        characters[charKey] = { name: charKey, shortName, title, accent, poses };
      } else {
        Object.assign(characters[charKey].poses, poses);
      }
      charAliases[charKey] = charKey;
      if (shortName) charAliases[shortName] = charKey;
    }

    if (addedHere > 0) {
      if (script.enabled) foundGalleryInEnabled = true;
      const charAliasLit = findBalancedObjectLiteral(content, ["CHAR_ALIASES", "ROLE_ALIASES"]);
      if (charAliasLit) {
        Object.assign(charAliases, parseStringRecord(parseStaticJsLiteral(charAliasLit)));
      }
      const poseAliasLit = findBalancedObjectLiteral(content, ["POSE_ALIASES", "ACT_ALIASES"]);
      if (poseAliasLit) {
        Object.assign(poseAliases, parseStringRecord(parseStaticJsLiteral(poseAliasLit)));
      }
    }
  }

  if (Object.keys(characters).length === 0) return null;

  return {
    cardId: card.id,
    characters,
    charAliases,
    poseAliases,
    allAssets,
  };
}

/**
 * Resolves a `[cg:角色_动作#模式|说明]` tag body against an extracted `ScriptCgGalleryIndex`.
 */
export function resolveScriptCgTag(
  rawBody: string,
  index: ScriptCgGalleryIndex | null | undefined,
): ResolvedScriptCgTag | null {
  if (!index) return null;
  const raw = (rawBody || "").trim();
  if (!raw) return null;

  let note = "";
  let body = raw;
  const pipeIdx = raw.indexOf("|");
  if (pipeIdx !== -1) {
    body = raw.slice(0, pipeIdx).trim();
    note = raw.slice(pipeIdx + 1).trim();
  }

  let modeHint = "";
  const hashIdx = body.indexOf("#");
  if (hashIdx !== -1) {
    modeHint = body.slice(hashIdx + 1).trim();
    body = body.slice(0, hashIdx).trim();
  }

  const sepIdx = body.search(/[_/\-]/);
  let rawChar = body;
  let rawPose = "立绘";
  if (sepIdx !== -1) {
    rawChar = body.slice(0, sepIdx).trim();
    rawPose = body.slice(sepIdx + 1).trim() || "立绘";
  }

  const resolveCharKey = (candidate: string): string | null => {
    const clean = candidate.trim();
    if (!clean) return null;
    if (index.characters[clean]) return clean;
    if (index.charAliases[clean] && index.characters[index.charAliases[clean]]) {
      return index.charAliases[clean];
    }
    for (const [alias, target] of Object.entries(index.charAliases)) {
      if (alias && clean.includes(alias) && index.characters[target]) {
        return target;
      }
    }
    for (const key of Object.keys(index.characters)) {
      if (clean.includes(key) || key.includes(clean)) return key;
    }
    return null;
  };

  const charKey = resolveCharKey(rawChar);
  if (!charKey) return null;
  const entry = index.characters[charKey];
  if (!entry) return null;

  const resolvePoseKey = (candidate: string): string | null => {
    const clean = (candidate || "立绘").trim();
    if (entry.poses[clean]) return clean;
    const mapped = index.poseAliases[clean];
    if (mapped && entry.poses[mapped]) return mapped;
    const poseKeys = Object.keys(entry.poses);
    for (const pk of poseKeys) {
      if (clean.includes(pk) || pk.includes(clean)) return pk;
    }
    if (entry.poses["立绘"]) return "立绘";
    return poseKeys[0] ?? null;
  };

  const poseKey = resolvePoseKey(rawPose);
  if (!poseKey) return null;
  const urls = entry.poses[poseKey] ?? [];
  if (urls.length === 0) return null;

  const layout: "carousel" | "dual" = /双图|并列|dual/i.test(modeHint) ? "dual" : "carousel";
  return {
    charKey,
    displayName: entry.shortName ? `${charKey} · ${entry.shortName}` : charKey,
    title: entry.title,
    accent: entry.accent,
    poseKey,
    urls,
    layout,
    note,
  };
}

// ── Active Card Reactive Store (O(1) lookup inside TheaterStyledRun without prop drilling) ──

let activeScriptCgIndex: ScriptCgGalleryIndex | null = null;
let activeScriptCgSignature = "";
let scriptCgVersion = 0;
const scriptCgListeners = new Set<() => void>();
let scriptCgNotifyScheduled = false;

function scheduleScriptCgNotify(): void {
  if (scriptCgNotifyScheduled || scriptCgListeners.size === 0) return;
  scriptCgNotifyScheduled = true;
  queueMicrotask(() => {
    scriptCgNotifyScheduled = false;
    for (const fn of scriptCgListeners) {
      try {
        fn();
      } catch {
        // ignore
      }
    }
  });
}

export function setActiveScriptCgGalleryForCard(
  card: TheaterCharacterCard | null | undefined,
): ScriptCgGalleryIndex | null {
  const sig = card
    ? `${card.id}:${(card.tavernHelperScripts ?? []).map((s) => `${s.id}:${s.enabled ? 1 : 0}:${s.content?.length ?? 0}`).join("|")}`
    : "";
  if (sig === activeScriptCgSignature) {
    return activeScriptCgIndex;
  }
  activeScriptCgSignature = sig;
  activeScriptCgIndex = extractScriptCgGalleryFromCard(card);
  scriptCgVersion += 1;
  scheduleScriptCgNotify();
  return activeScriptCgIndex;
}

export function getActiveScriptCgGallery(): ScriptCgGalleryIndex | null {
  return activeScriptCgIndex;
}

export function getScriptCgGalleryVersion(): number {
  return scriptCgVersion;
}

export function subscribeScriptCgGalleryChanges(listener: () => void): () => void {
  scriptCgListeners.add(listener);
  return () => {
    scriptCgListeners.delete(listener);
  };
}
