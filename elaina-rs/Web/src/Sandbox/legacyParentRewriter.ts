/**
 * Pure JavaScript lexical scanner and scope-aware rewriter for legacy SillyTavern
 * `parent` / `top` DOM script references inside sandboxed iframes.
 * Extracted from `Sandbox/host.ts` to keep pure JS syntax rewriting isolated from DOM/RPC host logic.
 */

const NON_METHOD_KEYWORDS = new Set([
  "if",
  "while",
  "for",
  "with",
  "switch",
  "return",
  "throw",
  "await",
  "yield",
  "typeof",
  "delete",
  "void",
  "new",
  "in",
  "of",
  "instanceof",
  "case",
  "else",
  "do",
  "try",
]);

function splitTopLevelCommas(src: string): string[] {
  const parts: string[] = [];
  let depthParen = 0;
  let depthBrace = 0;
  let depthBracket = 0;
  let start = 0;
  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i];
    if (ch === "(") depthParen += 1;
    else if (ch === ")" && depthParen > 0) depthParen -= 1;
    else if (ch === "{") depthBrace += 1;
    else if (ch === "}" && depthBrace > 0) depthBrace -= 1;
    else if (ch === "[") depthBracket += 1;
    else if (ch === "]" && depthBracket > 0) depthBracket -= 1;
    else if (ch === "," && depthParen === 0 && depthBrace === 0 && depthBracket === 0) {
      parts.push(src.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(src.slice(start));
  return parts;
}

function stripTopLevelDefaultInitializer(segment: string): string {
  let depthParen = 0;
  let depthBrace = 0;
  let depthBracket = 0;
  for (let i = 0; i < segment.length; i += 1) {
    const ch = segment[i];
    if (ch === "(") depthParen += 1;
    else if (ch === ")" && depthParen > 0) depthParen -= 1;
    else if (ch === "{") depthBrace += 1;
    else if (ch === "}" && depthBrace > 0) depthBrace -= 1;
    else if (ch === "[") depthBracket += 1;
    else if (ch === "]" && depthBracket > 0) depthBracket -= 1;
    else if (
      ch === "=" &&
      depthParen === 0 &&
      depthBrace === 0 &&
      depthBracket === 0 &&
      segment[i + 1] !== "=" &&
      segment[i + 1] !== ">" &&
      segment[i - 1] !== "=" &&
      segment[i - 1] !== "!" &&
      segment[i - 1] !== "<" &&
      segment[i - 1] !== ">"
    ) {
      return segment.slice(0, i);
    }
  }
  return segment;
}

function findTopLevelColon(segment: string): number {
  let depthParen = 0;
  let depthBrace = 0;
  let depthBracket = 0;
  for (let i = 0; i < segment.length; i += 1) {
    const ch = segment[i];
    if (ch === "(") depthParen += 1;
    else if (ch === ")" && depthParen > 0) depthParen -= 1;
    else if (ch === "{") depthBrace += 1;
    else if (ch === "}" && depthBrace > 0) depthBrace -= 1;
    else if (ch === "[") depthBracket += 1;
    else if (ch === "]" && depthBracket > 0) depthBracket -= 1;
    else if (ch === ":" && depthParen === 0 && depthBrace === 0 && depthBracket === 0) {
      return i;
    }
  }
  return -1;
}

/**
 * Checks whether a JS binding pattern (identifier, rest, default, object/array destructuring)
 * declares `ident` as a local variable/parameter binding.
 */
function bindingPatternDeclaresIdent(pattern: string, ident: string): boolean {
  let trimmed = stripTopLevelDefaultInitializer(pattern).trim();
  if (!trimmed) return false;
  if (trimmed.startsWith("...")) {
    trimmed = trimmed.slice(3).trim();
  }
  if (trimmed === ident) return true;
  if (trimmed.startsWith("{") && trimmed.endsWith("}")) {
    const inner = trimmed.slice(1, -1);
    for (const entry of splitTopLevelCommas(inner)) {
      const cleaned = entry.trim();
      if (!cleaned) continue;
      if (cleaned.startsWith("...")) {
        if (bindingPatternDeclaresIdent(cleaned.slice(3), ident)) return true;
        continue;
      }
      const colonIdx = findTopLevelColon(cleaned);
      if (colonIdx !== -1) {
        if (bindingPatternDeclaresIdent(cleaned.slice(colonIdx + 1), ident)) return true;
      } else if (bindingPatternDeclaresIdent(cleaned, ident)) {
        return true;
      }
    }
    return false;
  }
  if (trimmed.startsWith("[") && trimmed.endsWith("]")) {
    const inner = trimmed.slice(1, -1);
    for (const elem of splitTopLevelCommas(inner)) {
      if (bindingPatternDeclaresIdent(elem, ident)) return true;
    }
    return false;
  }
  return false;
}

function findMatchingDelimiter(src: string, openIdx: number, openCh: string, closeCh: string): number {
  let depth = 0;
  for (let i = openIdx; i < src.length; i += 1) {
    const ch = src[i];
    if (ch === openCh) depth += 1;
    else if (ch === closeCh) {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

/**
 * Detects whether `ident` (`parent` or `top`) is locally bound anywhere in masked JS source
 * (declarations, destructuring, function/method/arrow parameters, or `catch` clauses).
 */
function hasLocalIdentifierBinding(maskedWithoutComments: string, ident: string): boolean {
  if (!new RegExp(`(?<![.\\w$])${ident}\\b`).test(maskedWithoutComments)) return false;

  // 1. Direct variable / function / class declarations.
  if (new RegExp(`\\b(?:const|let|var|function(?:\\s*\\*)?|class)\\s+${ident}\\b`).test(maskedWithoutComments)) {
    return true;
  }

  // 2. Single-argument arrow function parameter: `parent => ...`
  if (new RegExp(`(?<![.\\w$])${ident}\\s*=>`).test(maskedWithoutComments)) {
    return true;
  }

  // 3. Variable declarator lists (handles destructuring `const { parent } = ...`, `let [parent] = ...`,
  //    and multi-declarator `var a = 1, parent = el;`).
  const declRe = /\b(?:const|let|var)\b/g;
  let declMatch: RegExpExecArray | null;
  while ((declMatch = declRe.exec(maskedWithoutComments)) !== null) {
    let i = declMatch.index + declMatch[0].length;
    const len = maskedWithoutComments.length;
    while (i < len) {
      while (i < len && /\s/.test(maskedWithoutComments[i])) i += 1;
      if (i >= len || maskedWithoutComments[i] === ";" || maskedWithoutComments[i] === "}") break;

      const start = i;
      const ch = maskedWithoutComments[i];
      if (ch === "{" || ch === "[") {
        const closeIdx = findMatchingDelimiter(maskedWithoutComments, i, ch, ch === "{" ? "}" : "]");
        if (closeIdx === -1) break;
        const lhs = maskedWithoutComments.slice(start, closeIdx + 1);
        if (bindingPatternDeclaresIdent(lhs, ident)) return true;
        i = closeIdx + 1;
      } else if (/[A-Za-z_$]/.test(ch)) {
        let j = i + 1;
        while (j < len && /[\w$]/.test(maskedWithoutComments[j])) j += 1;
        const name = maskedWithoutComments.slice(i, j);
        if (name === ident) return true;
        i = j;
      } else {
        break;
      }

      // Advance past optional `= initializer` (or `in`/`of` in for-loops) to next `,` or statement end.
      let dp = 0;
      let db = 0;
      let dk = 0;
      let foundComma = false;
      while (i < len) {
        const c = maskedWithoutComments[i];
        if (c === "(") dp += 1;
        else if (c === ")") {
          if (dp === 0) break;
          dp -= 1;
        } else if (c === "{") db += 1;
        else if (c === "}") {
          if (db === 0) break;
          db -= 1;
        } else if (c === "[") dk += 1;
        else if (c === "]") {
          if (dk === 0) break;
          dk -= 1;
        } else if (dp === 0 && db === 0 && dk === 0) {
          if (c === ",") {
            i += 1;
            foundComma = true;
            break;
          }
          if (c === ";" || c === "\n" || c === "\r") {
            break;
          }
        }
        i += 1;
      }
      if (!foundComma) break;
    }
  }

  // 4. Function / method / arrow / catch parameter lists `(...)`.
  const len = maskedWithoutComments.length;
  for (let i = 0; i < len; i += 1) {
    if (maskedWithoutComments[i] !== "(") continue;
    const closeIdx = findMatchingDelimiter(maskedWithoutComments, i, "(", ")");
    if (closeIdx === -1) continue;
    const paramsStr = maskedWithoutComments.slice(i + 1, closeIdx);
    if (!paramsStr.includes(ident)) continue;

    // Inspect token immediately after `)`.
    let after = closeIdx + 1;
    while (after < len && /\s/.test(maskedWithoutComments[after])) after += 1;
    const followedByArrow = maskedWithoutComments.slice(after, after + 2) === "=>";
    const followedByBrace = maskedWithoutComments[after] === "{";

    if (!followedByArrow && !followedByBrace) continue;

    let isParamList = followedByArrow;
    if (!isParamList && followedByBrace) {
      // Inspect token immediately before `(` to distinguish `function/method/catch(...) {`
      // from control statements like `if (parent) {` or `while (parent) {`.
      let beforeEnd = i - 1;
      while (beforeEnd >= 0 && /\s/.test(maskedWithoutComments[beforeEnd])) beforeEnd -= 1;
      if (beforeEnd >= 0 && maskedWithoutComments[beforeEnd] === "*") {
        // Generator function `function*(...) {` or generator method `*m(...) {`
        isParamList = true;
      } else if (beforeEnd >= 0 && /[\w$]/.test(maskedWithoutComments[beforeEnd])) {
        let beforeStart = beforeEnd;
        while (beforeStart > 0 && /[\w$]/.test(maskedWithoutComments[beforeStart - 1])) {
          beforeStart -= 1;
        }
        const prevIdent = maskedWithoutComments.slice(beforeStart, beforeEnd + 1);
        isParamList = prevIdent === "catch" || prevIdent === "function" || !NON_METHOD_KEYWORDS.has(prevIdent);
      }
    }

    if (!isParamList) continue;
    for (const param of splitTopLevelCommas(paramsStr)) {
      if (bindingPatternDeclaresIdent(param, ident)) return true;
    }
  }

  return false;
}

const VIRTUAL_PARENT_WINDOW_PROP_ALLOWLIST =
  "(?:document|window|self|parent|top|SillyTavern|TavernHelper|Mvu|jQuery|\\$|_|z|toastr|EjsTemplate|triggerSlash|getAllVariables|getVariables|localStorage|sessionStorage|innerWidth|innerHeight|outerWidth|outerHeight|devicePixelRatio|scrollX|scrollY|visualViewport|getComputedStyle|matchMedia|addEventListener|removeEventListener|dispatchEvent|requestAnimationFrame|cancelAnimationFrame|setTimeout|clearTimeout|setInterval|clearInterval|confirm|location|navigator|screen|name1|HTMLTextAreaElement|HTMLInputElement|HTMLDialogElement|Event|MouseEvent|KeyboardEvent|CustomEvent|MutationObserver|ResizeObserver|BroadcastChannel|indexedDB|URL|crypto|Audio|Node|Element|HTMLElement|Document)";

const BARE_PARENT_ALLOWLIST_RE = new RegExp(
  `(?<![.\\w$])parent(?=\\s*\\??\\.\\s*${VIRTUAL_PARENT_WINDOW_PROP_ALLOWLIST}\\b)`,
  "g",
);

const BARE_TOP_ALLOWLIST_RE = new RegExp(
  `(?<![.\\w$])top(?=\\s*\\??\\.\\s*${VIRTUAL_PARENT_WINDOW_PROP_ALLOWLIST}\\b)`,
  "g",
);

export function rewriteLegacyParentDomScript(source: string): string {
  if (!source) return source;
  // Fast path: skip lexing when neither `parent` nor `top` appears anywhere in the script.
  if (!/(?<![\w$])(?:parent|top)\b/.test(source)) return source;

  // Mask strings, template text chunks, regex literals, and comments so literals & comments
  // are restored verbatim and never mutated.
  const { masked, commentPlaceholderRe, restore } = maskJsLiteralsAndComments(source);
  const codeForBindingCheck = masked.replace(commentPlaceholderRe, " ");
  if (!/(?<![\w$])(?:parent|top)\b/.test(codeForBindingCheck)) return source;

  // Always rewrite explicit `window.parent` / `window.top` / `self.parent` / `self.top` /
  // `globalThis.parent` / `globalThis.top` (except `.postMessage`) outside literals/comments.
  let out = masked
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.document\b/g,
      "window.__elainaVirtualParentDoc",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.SillyTavern\b/g,
      "window.SillyTavern",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.HTMLTextAreaElement\b/g,
      "window.HTMLTextAreaElement",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.Event\b/g,
      "window.Event",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\b(?!\s*\??\.\s*postMessage\b)/g,
      "window.__elainaVirtualParentWindow",
    );

  // For bare `parent` (only when NOT locally bound as a var/let/const/param/catch/destructuring):
  // rewrite ONLY `parent.<allowlistedWindowProp>` and non-parameter boolean/comparison checks
  // like `(parent && parent.window)` or `parent !== window` — never DOM methods (`parent.appendChild`)
  // and never parameter lists (`, parent)`).
  if (!hasLocalIdentifierBinding(codeForBindingCheck, "parent")) {
    out = out
      .replace(/(?<![.\w$])parent\??\.document\b/g, "window.__elainaVirtualParentDoc")
      .replace(/(?<![.\w$])parent\??\.SillyTavern\b/g, "window.SillyTavern")
      .replace(/(?<![.\w$])parent\??\.HTMLTextAreaElement\b/g, "window.HTMLTextAreaElement")
      .replace(/(?<![.\w$])parent\??\.Event\b/g, "window.Event")
      .replace(BARE_PARENT_ALLOWLIST_RE, "window.__elainaVirtualParentWindow")
      .replace(
        /(?<![.\w$])parent\b(?=\s*(?:&&|\|\||===|!==|==|!=|\?(?!\.)))/g,
        "window.__elainaVirtualParentWindow",
      )
      .replace(
        /((?:===|!==|==|!=)\s*)parent\b(?!\s*(?:\??\.|:))/g,
        "$1window.__elainaVirtualParentWindow",
      );
  }

  if (!hasLocalIdentifierBinding(codeForBindingCheck, "top")) {
    out = out
      .replace(/(?<![.\w$])top\??\.document\b/g, "window.__elainaVirtualParentDoc")
      .replace(/(?<![.\w$])top\??\.SillyTavern\b/g, "window.SillyTavern")
      .replace(/(?<![.\w$])top\??\.HTMLTextAreaElement\b/g, "window.HTMLTextAreaElement")
      .replace(/(?<![.\w$])top\??\.Event\b/g, "window.Event")
      .replace(BARE_TOP_ALLOWLIST_RE, "window.__elainaVirtualParentWindow");
  }

  return restore(out);
}

const HOST_REGEX_PREFIX_KEYWORDS = new Set([
  "return",
  "case",
  "throw",
  "delete",
  "void",
  "typeof",
  "yield",
  "await",
  "in",
  "instanceof",
  "of",
  "new",
  "else",
  "do",
  "export",
  "default",
]);
const HOST_CONTROL_PAREN_KEYWORDS = new Set(["if", "while", "for", "with"]);

export interface MaskedJsResult {
  masked: string;
  tokens: string[];
  prefix: string;
  commentPlaceholderRe: RegExp;
  restore: (text: string) => string;
}

/**
 * Lexes JS comments, string literals, template literal static chunks, and regex literals.
 * In `mask` mode, replaces each literal/comment with a collision-free placeholder and returns
 * a verbatim `restore` function; in `strip` mode, replaces them with neutral tokens (`""`/spaces)
 * for syntax inspection such as `hasTopLevelEsmSyntax`.
 */
function scanJsCommentsStringsAndRegex(source: string, mode: "strip"): string;
function scanJsCommentsStringsAndRegex(source: string, mode: "mask"): MaskedJsResult;
function scanJsCommentsStringsAndRegex(
  source: string,
  mode: "strip" | "mask",
): string | MaskedJsResult {
  const out: string[] = [];
  const tokens: string[] = [];
  let prefix = "__ELAINA_MSK_";
  if (mode === "mask") {
    while (source.includes(prefix)) {
      prefix += "_";
    }
  }
  const pushMaskedLiteral = (raw: string) => {
    const id = tokens.length;
    tokens.push(raw);
    out.push(`${prefix}${id}__`);
  };
  const pushMaskedComment = (raw: string) => {
    const id = tokens.length;
    tokens.push(raw);
    out.push(`/*${prefix}${id}__*/`);
  };

  const len = source.length;
  let i = 0;
  const templateBraceStack: number[] = [];
  const parenIsControlStack: boolean[] = [];
  let canStartRegex = true;
  let lastIdentWasControl = false;

  const scanTemplateChunk = (scanFrom: number, chunkStart: number): number => {
    let j = scanFrom;
    while (j < len) {
      const ch = source[j];
      if (ch === "\\") {
        j += 2;
        continue;
      }
      if (ch === "`") {
        if (mode === "mask") {
          pushMaskedLiteral(source.slice(chunkStart, j + 1));
        } else {
          out.push('""');
        }
        canStartRegex = false;
        lastIdentWasControl = false;
        return j + 1;
      }
      if (ch === "$" && j + 1 < len && source[j + 1] === "{") {
        if (mode === "mask") {
          pushMaskedLiteral(source.slice(chunkStart, j));
        }
        out.push("${");
        templateBraceStack.push(0);
        canStartRegex = true;
        lastIdentWasControl = false;
        return j + 2;
      }
      j += 1;
    }
    if (mode === "mask") {
      pushMaskedLiteral(source.slice(chunkStart, len));
    } else {
      out.push('""');
    }
    canStartRegex = false;
    lastIdentWasControl = false;
    return len;
  };

  while (i < len) {
    const ch = source[i];
    const next = i + 1 < len ? source[i + 1] : "";

    if (ch === "/" && next === "/") {
      let j = i + 2;
      while (j < len && source[j] !== "\n" && source[j] !== "\r") j += 1;
      if (mode === "mask") {
        pushMaskedComment(source.slice(i, j));
      } else {
        out.push(" ");
      }
      i = j;
      continue;
    }
    if (ch === "/" && next === "*") {
      let j = i + 2;
      let hadNewline = false;
      while (j + 1 < len && !(source[j] === "*" && source[j + 1] === "/")) {
        if (source[j] === "\n") hadNewline = true;
        j += 1;
      }
      j = j + 1 < len ? j + 2 : len;
      if (mode === "mask") {
        pushMaskedComment(source.slice(i, j));
      } else {
        out.push(hadNewline ? "\n" : " ");
      }
      i = j;
      continue;
    }
    if (ch === "/" && canStartRegex) {
      let j = i + 1;
      let inCharClass = false;
      let closed = false;
      while (j < len) {
        const c = source[j];
        if (c === "\\") {
          if (j + 1 >= len || source[j + 1] === "\n" || source[j + 1] === "\r") break;
          j += 2;
          continue;
        }
        if (c === "\n" || c === "\r") break;
        if (c === "[") {
          inCharClass = true;
          j += 1;
          continue;
        }
        if (c === "]") {
          inCharClass = false;
          j += 1;
          continue;
        }
        if (c === "/" && !inCharClass) {
          j += 1;
          while (j < len && /[A-Za-z]/.test(source[j])) j += 1;
          closed = true;
          break;
        }
        j += 1;
      }
      if (closed) {
        if (mode === "mask") {
          pushMaskedLiteral(source.slice(i, j));
        } else {
          out.push('""');
        }
        canStartRegex = false;
        lastIdentWasControl = false;
        i = j;
        continue;
      }
    }
    if (ch === "'" || ch === '"') {
      const quote = ch;
      let j = i + 1;
      while (j < len) {
        if (source[j] === "\\") {
          if (source[j + 1] === "\r" && source[j + 2] === "\n") {
            j += 3;
          } else {
            j += 2;
          }
          continue;
        }
        if (source[j] === quote || source[j] === "\n") {
          if (source[j] === quote) j += 1;
          break;
        }
        j += 1;
      }
      if (mode === "mask") {
        pushMaskedLiteral(source.slice(i, j));
      } else {
        out.push('""');
      }
      canStartRegex = false;
      lastIdentWasControl = false;
      i = j;
      continue;
    }
    if (ch === "`") {
      i = scanTemplateChunk(i + 1, i);
      continue;
    }
    if (templateBraceStack.length > 0) {
      if (ch === "{") {
        templateBraceStack[templateBraceStack.length - 1] += 1;
        out.push(ch);
        canStartRegex = true;
        lastIdentWasControl = false;
        i += 1;
        continue;
      }
      if (ch === "}") {
        const depth = templateBraceStack[templateBraceStack.length - 1];
        if (depth === 0) {
          templateBraceStack.pop();
          out.push("}");
          i = scanTemplateChunk(i + 1, i + 1);
          continue;
        }
        templateBraceStack[templateBraceStack.length - 1] = depth - 1;
        out.push(ch);
        canStartRegex = true;
        lastIdentWasControl = false;
        i += 1;
        continue;
      }
    }

    if (/[A-Za-z_$]/.test(ch)) {
      let j = i + 1;
      while (j < len && /[\w$]/.test(source[j])) j += 1;
      const ident = source.slice(i, j);
      out.push(ident);
      lastIdentWasControl = HOST_CONTROL_PAREN_KEYWORDS.has(ident);
      canStartRegex = HOST_REGEX_PREFIX_KEYWORDS.has(ident);
      i = j;
      continue;
    }
    if (/[0-9]/.test(ch)) {
      let j = i + 1;
      while (j < len && /[\w.]/.test(source[j])) j += 1;
      out.push(source.slice(i, j));
      canStartRegex = false;
      lastIdentWasControl = false;
      i = j;
      continue;
    }
    if (ch === "(") {
      parenIsControlStack.push(lastIdentWasControl);
      lastIdentWasControl = false;
      canStartRegex = true;
    } else if (ch === ")") {
      canStartRegex = parenIsControlStack.pop() ?? false;
      lastIdentWasControl = false;
    } else if (ch === "]") {
      canStartRegex = false;
      lastIdentWasControl = false;
    } else if (ch === "+" && next === "+") {
      out.push("++");
      lastIdentWasControl = false;
      i += 2;
      continue;
    } else if (ch === "-" && next === "-") {
      out.push("--");
      lastIdentWasControl = false;
      i += 2;
      continue;
    } else if (!/\s/.test(ch)) {
      canStartRegex = true;
      lastIdentWasControl = false;
    }

    out.push(ch);
    i += 1;
  }

  const joined = out.join("");
  if (mode === "strip") return joined;
  const commentPlaceholderRe = new RegExp(`/\\*${prefix}(\\d+)__\\*/`, "g");
  const restoreRe = new RegExp(`/\\*${prefix}(\\d+)__\\*/|${prefix}(\\d+)__`, "g");
  return {
    masked: joined,
    tokens,
    prefix,
    commentPlaceholderRe,
    restore: (text: string) =>
      text.replace(restoreRe, (_m, cmtIdx?: string, litIdx?: string) => {
        const idx = Number(cmtIdx ?? litIdx);
        return tokens[idx] ?? "";
      }),
  };
}

export function maskJsLiteralsAndComments(source: string): MaskedJsResult {
  return scanJsCommentsStringsAndRegex(source, "mask");
}

export function stripJsCommentsStringsAndRegex(source: string): string {
  return scanJsCommentsStringsAndRegex(source, "strip");
}
