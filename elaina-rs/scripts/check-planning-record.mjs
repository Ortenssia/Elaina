#!/usr/bin/env node
import { execFileSync } from "node:child_process";

const git = (args) => execFileSync("git", args, { encoding: "utf8" }).trim();

const normalizePath = (file) => file.replace(/\\/g, "/");

const isPlanningRecord = (file) => {
  const normalized = normalizePath(file);
  return [
    /^elaina-rs\/Docs\/programs\/[^/]+\.md$/,
    /^elaina-rs\/Docs\/reference\/[^/]+\.md$/,
    /^elaina-rs\/Docs\/PRERELEASE_CHECKLIST\.md$/,
    /^elaina-rs\/Docs\/OBJECT_ARCHITECTURE_STATUS\.md$/,
  ].some((pattern) => pattern.test(normalized));
};

const isIgnoredGeneratedPath = (file) => {
  const normalized = normalizePath(file);
  return [
    /^elaina-rs\/target\//,
    /^elaina-rs\/Web\/dist\//,
    /^elaina-rs\/Web\/node_modules\//,
  ].some((pattern) => pattern.test(normalized));
};

const stagedOutput = git(["diff", "--cached", "--name-only", "--diff-filter=ACMR"]);
const stagedFiles = stagedOutput ? stagedOutput.split(/\r?\n/).map(normalizePath) : [];

if (stagedFiles.length === 0) {
  process.exit(0);
}

const planningRecords = stagedFiles.filter(isPlanningRecord);
const governedChanges = stagedFiles.filter(
  (file) => !isPlanningRecord(file) && !isIgnoredGeneratedPath(file),
);

if (governedChanges.length === 0 || planningRecords.length > 0) {
  process.exit(0);
}

const bulletList = governedChanges.map((file) => `  - ${file}`).join("\n");

console.error(`
Planning guard failed.

Governed files are staged without a planning record:
${bulletList}

Before editing governed files, read:
  - elaina-rs/Docs/README.md
  - elaina-rs/Docs/ENGINEERING_GUIDE.md
  - the one relevant Docs/programs or Docs/reference file selected from the guide

Then stage a planning/result record in one of:
  - elaina-rs/Docs/programs/*.md
  - elaina-rs/Docs/reference/*.md
  - elaina-rs/Docs/PRERELEASE_CHECKLIST.md
  - elaina-rs/Docs/OBJECT_ARCHITECTURE_STATUS.md

No plan, no code change.
`);

process.exit(1);
