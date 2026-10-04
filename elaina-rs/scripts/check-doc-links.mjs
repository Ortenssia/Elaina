#!/usr/bin/env node
// Checks relative links and heading anchors in maintained documentation:
// Docs/ (except archive/), the root and workspace READMEs and Config/README.md.
// Archived documents are not scanned, but links from maintained documents into
// archive/ must resolve. External URLs are not fetched.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const workspaceRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(workspaceRoot, "..");
const docsRoot = join(workspaceRoot, "Docs");
const archiveRoot = join(docsRoot, "archive");

const collectMarkdown = (directory) =>
  readdirSync(directory).flatMap((entry) => {
    const path = join(directory, entry);
    if (statSync(path).isDirectory()) {
      return path === archiveRoot ? [] : collectMarkdown(path);
    }
    return entry.endsWith(".md") ? [path] : [];
  });

const sources = [
  ...collectMarkdown(docsRoot),
  join(repoRoot, "README.md"),
  join(repoRoot, "CHANGELOG.md"),
  join(workspaceRoot, "README.md"),
  join(repoRoot, "Config", "README.md"),
].filter((path) => existsSync(path));

// Yields [lineNumber, line] outside fenced code blocks.
function* proseLines(text) {
  let fence = null;
  const lines = text.split(/\r?\n/);
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index];
    const marker = line.match(/^\s*(`{3,}|~{3,})/)?.[1];
    if (fence) {
      if (marker && marker[0] === fence[0] && marker.length >= fence.length) fence = null;
      continue;
    }
    if (marker) {
      fence = marker;
      continue;
    }
    yield [index + 1, line];
  }
}

// GitHub-style heading slugs, including -1, -2 suffixes for duplicates.
const slugify = (heading) =>
  heading
    .trim()
    .toLowerCase()
    .replace(/<[^>]+>/g, "")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, "")
    .replace(/ /g, "-");

const anchorCache = new Map();
const anchorsOf = (path) => {
  if (!anchorCache.has(path)) {
    const anchors = new Set();
    const counts = new Map();
    for (const [, line] of proseLines(readFileSync(path, "utf8"))) {
      const heading = line.match(/^#{1,6}\s+(.*?)\s*#*\s*$/)?.[1];
      if (heading !== undefined) {
        const base = slugify(heading);
        const seen = counts.get(base) ?? 0;
        counts.set(base, seen + 1);
        anchors.add(seen === 0 ? base : `${base}-${seen}`);
      }
      for (const match of line.matchAll(/<a\s+(?:name|id)="([^"]+)"/g)) anchors.add(match[1]);
    }
    anchorCache.set(path, anchors);
  }
  return anchorCache.get(path);
};

const linkTargets = (line) => {
  const withoutCode = line.replace(/(`+)[\s\S]*?\1/g, "");
  const targets = [];
  for (const match of withoutCode.matchAll(/\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)/g)) targets.push(match[1]);
  const definition = withoutCode.match(/^\s{0,3}\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)/);
  if (definition) targets.push(definition[1]);
  return targets;
};

const decode = (value) => {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
};

const display = (path) => relative(repoRoot, path).split("\\").join("/");
const problems = [];
let checked = 0;

for (const source of sources) {
  for (const [lineNumber, line] of proseLines(readFileSync(source, "utf8"))) {
    for (const target of linkTargets(line)) {
      if (/^[a-z][a-z0-9+.-]*:/i.test(target)) continue; // http:, mailto:, ...
      checked += 1;
      const [rawPath, rawAnchor] = target.split("#", 2);
      const pathPart = decode(rawPath.split("?")[0]);
      let resolved = source;
      if (pathPart) {
        resolved = pathPart.startsWith("/") ? join(repoRoot, pathPart) : resolve(dirname(source), pathPart);
        if (!existsSync(resolved)) {
          // Allow editor-style line suffixes such as file.rs:42 or file.rs:42:7.
          const withoutLine = resolved.replace(/:\d+(?::\d+)?$/, "");
          if (withoutLine === resolved || !existsSync(withoutLine)) {
            problems.push(`${display(source)}:${lineNumber}: missing target ${target}`);
            continue;
          }
          resolved = withoutLine;
        }
      }
      if (rawAnchor && resolved.endsWith(".md") && statSync(resolved).isFile()) {
        if (!anchorsOf(resolved).has(decode(rawAnchor).toLowerCase())) {
          problems.push(`${display(source)}:${lineNumber}: missing anchor ${target}`);
        }
      }
    }
  }
}

if (problems.length > 0) {
  console.error(`Documentation link check failed (${problems.length} of ${checked} links):`);
  for (const problem of problems) console.error(`- ${problem}`);
  process.exit(1);
}

console.log(`Documentation link check passed: ${checked} links in ${sources.length} files.`);
