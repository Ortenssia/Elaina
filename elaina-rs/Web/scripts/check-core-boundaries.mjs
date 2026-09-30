import { spawnSync } from "node:child_process";
import {
  mkdirSync,
  mkdtempSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = fileURLToPath(new URL("../..", import.meta.url));
const coreSrc = join(repoRoot, "crates", "core", "src");

const crateReferencePattern = (paths) =>
  String.raw`\bcrate::(?:${paths})\b|\bcrate::\{(?:(?!\}\s*;)[\s\S])*?\b(?:${paths})\b`;

const engineInfraPattern = String.raw`\bcrate::infra\b(?!::life_persistence(?:\b|::))|\bcrate::\{(?:(?!\}\s*;)[\s\S])*?\binfra\b(?!::life_persistence(?:\b|::))`;

const RULES = [
  {
    id: "infra-provider-concrete-layer",
    name: "infra/providers references service/runtime/engine",
    target: "infra/providers",
    pattern: crateReferencePattern("service|runtime|engine"),
    multiline: true,
    pcre2: true,
  },
  {
    id: "interface-concrete-layer",
    name: "interface references concrete layers",
    target: "interface",
    pattern: crateReferencePattern(
      "runtime|service|domain|infra|engine|renderer|plugin|ops",
    ),
    multiline: true,
    pcre2: true,
  },
  {
    id: "domain-life-concrete-layer",
    name: "domain/life references runtime/service/infra",
    target: "domain/life",
    pattern: crateReferencePattern("runtime|service|infra"),
    multiline: true,
    pcre2: true,
  },
  {
    id: "domain-memory-provider-client",
    name: "domain/memory references service providers",
    target: "domain/memory",
    pattern: crateReferencePattern("service::providers"),
    multiline: true,
    pcre2: true,
  },
  {
    id: "domain-memory-database-model",
    name: "domain/memory references concrete database models",
    target: "domain/memory",
    pattern: crateReferencePattern("infra::database::models"),
    multiline: true,
    pcre2: true,
  },
  {
    id: "engine-direct-infra",
    name: "engine references infra outside life persistence",
    target: "engine",
    pattern: engineInfraPattern,
    multiline: true,
    pcre2: true,
  },
  {
    id: "engine-raw-external-io",
    name: "engine references raw provider/database/filesystem APIs",
    target: "engine",
    pattern: String.raw`\b(?:reqwest|rusqlite|std::fs)\b`,
  },
  {
    id: "engine-provider-client",
    name: "engine references provider clients",
    target: "engine",
    pattern: crateReferencePattern("(?:infra|service)::providers"),
    multiline: true,
    pcre2: true,
  },
  {
    id: "domain-task-concrete-layer",
    name: "domain/task references runtime/service/infra",
    target: "domain/task.rs",
    pattern: crateReferencePattern("runtime|service|infra"),
    multiline: true,
    pcre2: true,
  },
  {
    id: "domain-ops",
    name: "domain references ops",
    target: "domain",
    pattern: crateReferencePattern("ops"),
    multiline: true,
    pcre2: true,
  },
  {
    id: "service-concrete-layer",
    name: "service references runtime/engine/renderer/plugin/ops",
    target: "service",
    pattern: crateReferencePattern("runtime|engine|renderer|plugin|ops"),
    multiline: true,
    pcre2: true,
  },
];

// Exact production debt: rule + path + line + complete trimmed source + count.
// Moving, changing, removing, or duplicating an occurrence requires review.
const KNOWN_DEBT = [].map(([ruleId, path, line, source]) => ({
  ruleId,
  path,
  line,
  source,
  count: 1,
}));

// Exact test-only matches replace fragile guesses based on source snippets.
// These include line identity: moving or changing one fails closed and requires
// an explicit review instead of silently broadening the exception.
const TEST_ONLY_MATCHES = [
  ["infra-provider-concrete-layer", "infra/providers/local_tts/tests.rs", 308, "let clean = crate::service::speech::tts_preflight::clean_voice_text("],
  ["infra-provider-concrete-layer", "infra/providers/local_tts/tests.rs", 349, "use crate::service::dialogue::companion_stream::CompanionBeatStreamParser;"],
  ["infra-provider-concrete-layer", "infra/providers/local_tts/tests.rs", 475, "let clean = crate::service::speech::tts_preflight::clean_voice_text(input);"],
  ["service-concrete-layer", "service/agent/runtime/intent_acceptance.rs", 178, "runtime: Arc<crate::runtime::AppRuntime>,"],
  ["service-concrete-layer", "service/agent/runtime/intent_acceptance.rs", 195, "let runtime = Arc::new(crate::runtime::AppRuntime::new_with_root("],
  ["engine-direct-infra", "engine/activity/effects.rs", 145, "use crate::infra::database::postgres_activity::PostgresActivityRepository;"],
  ["engine-direct-infra", "engine/activity/test_cartridges.rs", 23, "use crate::infra::database::postgres_activity::PostgresActivityRepository;"],
  ["engine-raw-external-io", "engine/life/mod.rs", 929, 'std::fs::create_dir_all(&path).expect("create test dir");'],
  ["engine-raw-external-io", "engine/life/mod.rs", 990, "std::fs::create_dir_all(state_path.parent().unwrap()).unwrap();"],
  ["engine-raw-external-io", "engine/life/mod.rs", 992, "std::fs::write(&state_path, future).unwrap();"],
  ["engine-raw-external-io", "engine/life/mod.rs", 1001, "assert_eq!(std::fs::read(&state_path).unwrap(), future);"],
  ["service-concrete-layer", "service/social_account/tests.rs", 23, "use crate::runtime::AppRuntime;"],
  ["service-concrete-layer", "service/agent/tool_adapter.rs", 280, "use crate::runtime::AppRuntime;"],
  ["service-concrete-layer", "service/activity/mod.rs", 15, "use crate::engine::activity::{ActivityService, ProcessActionResult, SeededRandomProvider};"],
  ["service-concrete-layer", "service/activity/builtin.rs", 187, "use crate::engine::activity::SeededRandomProvider;"],
  ["service-concrete-layer", "service/activity/trpg.rs", 707, "use crate::engine::activity::{ActivityService, ProcessActionResult, ReplayRandomProvider};"],
  ["service-concrete-layer", "service/activity/trpg.rs", 712, "fn engine_with_roll(id: &str, raw_roll: u64) -> crate::engine::activity::ActivityEngine {"],
  ["service-concrete-layer", "service/activity/trpg.rs", 730, "engine: &mut crate::engine::activity::ActivityEngine,"],
  ["service-concrete-layer", "service/activity/trpg.rs", 739, "fn state(engine: &crate::engine::activity::ActivityEngine) -> ThornRuinsState {"],
].map(([ruleId, path, line, source]) => ({
  ruleId,
  path,
  line,
  source,
  count: 1,
}));

class GateError extends Error {}

const normalizePath = (root, path) => {
  const rel = relative(resolve(root), resolve(path));
  if (!rel || rel === ".." || rel.startsWith(`..${sep}`) || isAbsolute(rel)) {
    throw new GateError(`path escapes core source root: ${path}`);
  }
  return rel.split(sep).join("/");
};

const runRipgrep = ({ root, rule, rgPath }) => {
  const target = resolve(root, rule.target);
  normalizePath(root, target);
  const result = spawnSync(
    rgPath,
    [
      "--json",
      "--no-config",
      "--no-ignore",
      "--color",
      "never",
      "--glob",
      "*.rs",
      ...(rule.pcre2 ? ["--pcre2"] : []),
      ...(rule.multiline ? ["--multiline"] : []),
      "--",
      rule.pattern,
      target,
    ],
    {
      cwd: root,
      encoding: "utf8",
      shell: false,
      windowsHide: true,
      timeout: 5000,
      maxBuffer: 16 * 1024 * 1024,
    },
  );

  if (result.error) {
    throw new GateError(`failed to execute rg for ${rule.id}: ${result.error.message}`);
  }
  if (result.signal !== null || (result.status !== 0 && result.status !== 1)) {
    throw new GateError(
      `rg failed for ${rule.id} (status=${result.status}, signal=${result.signal}): ${(result.stderr ?? "").trim()}`,
    );
  }
  if ((result.stderr ?? "").trim()) {
    throw new GateError(`rg wrote to stderr for ${rule.id}: ${result.stderr.trim()}`);
  }

  const findings = [];
  let matchEvents = 0;
  for (const line of (result.stdout ?? "").split(/\r?\n/)) {
    if (!line.trim()) continue;
    let event;
    try {
      event = JSON.parse(line);
    } catch (error) {
      throw new GateError(`invalid rg JSON for ${rule.id}: ${error.message}`);
    }
    if (event.type !== "match") continue;
    matchEvents += 1;
    const rawPath = event.data?.path?.text;
    const source = event.data?.lines?.text;
    const lineNumber = event.data?.line_number;
    const submatches = event.data?.submatches;
    if (
      typeof rawPath !== "string" ||
      typeof source !== "string" ||
      !Number.isInteger(lineNumber) ||
      !Array.isArray(submatches) ||
      submatches.length === 0
    ) {
      throw new GateError(`incomplete rg match data for ${rule.id}`);
    }
    const absolutePath = isAbsolute(rawPath) ? rawPath : resolve(root, rawPath);
    const sourceBytes = Buffer.from(source, "utf8");
    for (const submatch of submatches) {
      if (!Number.isInteger(submatch?.start) || typeof submatch?.match?.text !== "string") {
        throw new GateError(`incomplete rg submatch data for ${rule.id}`);
      }
      let lineOffset = 0;
      for (let index = 0; index < submatch.start; index += 1) {
        if (sourceBytes[index] === 10) lineOffset += 1;
      }
      const lineStart = sourceBytes.lastIndexOf(10, Math.max(0, submatch.start - 1)) + 1;
      const nextNewline = sourceBytes.indexOf(10, submatch.start);
      const lineEnd = nextNewline === -1 ? sourceBytes.length : nextNewline;
      const matchedText = submatch.match.text;
      findings.push({
        ruleId: rule.id,
        ruleName: rule.name,
        path: normalizePath(root, absolutePath),
        line: lineNumber + lineOffset,
        source: matchedText.includes("\n")
          ? matchedText.replace(/\s+/g, " ").trim()
          : sourceBytes.subarray(lineStart, lineEnd).toString("utf8").trim(),
      });
    }
  }
  if ((result.status === 0) !== (matchEvents > 0)) {
    throw new GateError(`rg status/match mismatch for ${rule.id}`);
  }
  return findings;
};

const keyFor = (entry) =>
  [entry.ruleId, entry.path, entry.line, entry.source].join("\0");

const validateBaseline = (entries, rules, label) => {
  const ruleIds = new Set(rules.map((rule) => rule.id));
  const keys = new Set();
  for (const entry of entries) {
    const key = keyFor(entry);
    if (
      !ruleIds.has(entry.ruleId) ||
      !entry.path ||
      entry.path.includes("\\") ||
      entry.path.startsWith("/") ||
      entry.path.split("/").includes("..") ||
      entry.source !== entry.source?.trim() ||
      !Number.isInteger(entry.count) ||
      entry.count <= 0 ||
      !Number.isInteger(entry.line) ||
      entry.line <= 0 ||
      keys.has(key)
    ) {
      throw new GateError(`invalid ${label} entry: ${entry.ruleId ?? "unknown"}`);
    }
    keys.add(key);
  }
};

const subtractBaseline = (findings, baseline) => {
  const remaining = new Map(
    baseline.map((entry) => [keyFor(entry), entry.count]),
  );
  const recognized = [];
  const unmatched = [];
  for (const finding of findings) {
    const key = keyFor(finding);
    const count = remaining.get(key) ?? 0;
    if (count > 0) {
      recognized.push(finding);
      remaining.set(key, count - 1);
    } else {
      unmatched.push(finding);
    }
  }
  const stale = baseline
    .map((entry) => ({ ...entry, missing: remaining.get(keyFor(entry)) ?? 0 }))
    .filter((entry) => entry.missing > 0);
  return { recognized, unmatched, stale };
};

const evaluate = ({
  root = coreSrc,
  rules = RULES,
  knownDebt = KNOWN_DEBT,
  testOnly = TEST_ONLY_MATCHES,
  rgPath = "rg",
} = {}) => {
  validateBaseline(knownDebt, rules, "known-debt");
  validateBaseline(testOnly, rules, "test-only");
  const findings = rules.flatMap((rule) => runRipgrep({ root, rule, rgPath }));
  findings.sort(
    (a, b) =>
      a.ruleId.localeCompare(b.ruleId) ||
      a.path.localeCompare(b.path) ||
      a.line - b.line ||
      a.source.localeCompare(b.source),
  );
  const tests = subtractBaseline(findings, testOnly);
  const debt = subtractBaseline(tests.unmatched, knownDebt);
  return {
    findings,
    testOnly: tests.recognized,
    staleTests: tests.stale,
    known: debt.recognized,
    unexpected: debt.unmatched,
    staleDebt: debt.stale,
  };
};

const printReport = (result) => {
  for (const rule of RULES) {
    const known = result.known.filter((item) => item.ruleId === rule.id);
    const added = result.unexpected.filter((item) => item.ruleId === rule.id);
    const tests = result.testOnly.filter((item) => item.ruleId === rule.id).length;
    const suffix = tests ? `; ${tests} exact test-only match(es) excluded` : "";
    if (added.length) console.error(`  FAIL  ${rule.name}: ${added.length} new${suffix}`);
    else if (known.length) console.log(`  DEBT  ${rule.name}: ${known.length} known${suffix}`);
    else console.log(`  PASS  ${rule.name}${suffix}`);
    for (const item of [...known, ...added]) {
      const label = added.includes(item) ? "NEW  " : "KNOWN";
      console.log(`         ${label} ${item.path}:${item.line} ${item.source}`);
    }
  }
  for (const [label, stale] of [
    ["TEST-ONLY", result.staleTests],
    ["DEBT", result.staleDebt],
  ]) {
    for (const item of stale) {
      console.error(
        `  FAIL  stale ${label} entry: ${item.ruleId} ${item.path}${item.line ? `:${item.line}` : ""} x${item.missing}`,
      );
    }
  }
  const staleCount = [...result.staleTests, ...result.staleDebt].reduce(
    (sum, item) => sum + item.missing,
    0,
  );
  if (result.unexpected.length || staleCount) {
    console.error(
      `\nCore boundary gate failed: ${result.unexpected.length} new violation(s), ${staleCount} stale baseline occurrence(s).`,
    );
    return false;
  }
  console.log(
    `\nCore boundary gate passed with ${result.known.length} known debt occurrence(s) and no new violations.`,
  );
  return true;
};

const assert = (condition, message) => {
  if (!condition) throw new GateError(`self-test failed: ${message}`);
};

const runSelfTest = () => {
  const tempRoot = mkdtempSync(join(tmpdir(), "elaina-boundary-gate-"));
  const root = join(tempRoot, "core-src");
  const write = (path, content) => {
    const absolute = join(root, ...path.split("/"));
    mkdirSync(dirname(absolute), { recursive: true });
    writeFileSync(absolute, content, "utf8");
  };
  const fixture = `#[cfg(test)]
mod tests {
    fn ignored(_: crate::infra::OnlyInTest) {}
}

pub fn production(_: crate::infra::ProductionViolation) {}
`;
  try {
    write(
      "interface/fixture.rs",
      `${fixture}use crate::{infra::GroupedViolation, Result};\nuse crate::infra as storage;\n`,
    );
    write("domain/life/mod.rs", "pub struct Life;\n");
    write("domain/memory/mod.rs", "pub struct Memory;\n");
    write("domain/task.rs", "pub struct Task;\n");
    write("engine/mod.rs", "pub struct Engine;\n");
    write("service/mod.rs", "pub struct Service;\n");
    write("infra/providers/mod.rs", "pub struct Provider;\n");
    const allowedTest = [{
      ruleId: "interface-concrete-layer",
      path: "interface/fixture.rs",
      line: 3,
      source: "fn ignored(_: crate::infra::OnlyInTest) {}",
      count: 1,
    }];
    const initial = evaluate({ root, knownDebt: [], testOnly: allowedTest });
    assert(initial.testOnly.length === 1, "test-only match was not suppressed");
    assert(initial.unexpected.length === 3, "direct/grouped/alias violations were not detected");

    write("interface/fixture.rs", fixture);
    const oneFinding = evaluate({ root, knownDebt: [], testOnly: allowedTest });
    assert(oneFinding.unexpected.length === 1, "single production violation was not isolated");
    const finding = oneFinding.unexpected[0];
    const debt = [{ ...finding, count: 1 }];
    const recognized = evaluate({ root, knownDebt: debt, testOnly: allowedTest });
    assert(recognized.known.length === 1 && recognized.unexpected.length === 0, "exact debt was not recognized");

    write("interface/fixture.rs", `\n${fixture}`);
    const shifted = evaluate({
      root,
      knownDebt: debt,
      testOnly: [{ ...allowedTest[0], line: 4 }],
    });
    assert(
      shifted.unexpected.length === 1 && shifted.staleDebt.length === 1,
      "moving debt did not fail closed",
    );

    const duplicateLine = "pub fn duplicate(_: crate::infra::Same, _: crate::infra::Same) {}\n";
    write("interface/fixture.rs", duplicateLine);
    const duplicateFindings = evaluate({ root, knownDebt: [], testOnly: [] });
    assert(duplicateFindings.unexpected.length === 2, "duplicate submatches were not counted");
    const duplicateDebt = [{ ...duplicateFindings.unexpected[0], count: 1 }];
    const duplicate = evaluate({ root, knownDebt: duplicateDebt, testOnly: [] });
    assert(duplicate.known.length === 1 && duplicate.unexpected.length === 1, "debt multiplicity failed");
    const stale = evaluate({
      root,
      knownDebt: [{ ...duplicateDebt[0], count: 3 }],
      testOnly: [],
    });
    assert(stale.unexpected.length === 0 && stale.staleDebt[0]?.missing === 1, "stale debt was not detected");

    write("infra/providers/mod.rs", "use crate::service::speech::TtsService;\n");
    const providerRule = RULES.find((rule) => rule.id === "infra-provider-concrete-layer");
    const reversed = evaluate({ root, rules: [providerRule], knownDebt: [], testOnly: [] });
    assert(reversed.unexpected.length === 1, "provider reverse dependency was not detected");
    write("infra/providers/mod.rs", "pub struct Provider;\n");

    const clean = evaluate({
      root,
      rules: [{ id: "clean", name: "clean", target: "domain/memory", pattern: "NO_MATCH_92f8a6" }],
      knownDebt: [],
      testOnly: [],
    });
    assert(clean.findings.length === 0, "rg status 1 was not accepted");

    let failedClosed = false;
    try {
      evaluate({
        root,
        rules: [RULES[0]],
        knownDebt: [],
        testOnly: [],
        rgPath: join(tempRoot, "missing-rg"),
      });
    } catch (error) {
      failedClosed = error instanceof GateError && error.message.includes("failed to execute rg");
    }
    assert(failedClosed, "missing rg did not fail closed");
    console.log("Core boundary gate self-test passed.");
  } finally {
    rmSync(tempRoot, { recursive: true, force: true });
  }
};

try {
  const args = process.argv.slice(2);
  if (args.length === 1 && args[0] === "--self-test") runSelfTest();
  else if (args.length) throw new GateError(`unknown argument(s): ${args.join(" ")}`);
  else if (!printReport(evaluate())) process.exitCode = 1;
} catch (error) {
  console.error(`Core boundary gate failed closed: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
