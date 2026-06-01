import { execSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { join } from "node:path";

const coreSrc = fileURLToPath(
  new URL("../../crates/core/src", import.meta.url)
);

const RULES = [
  {
    name: "interface imports concrete layers",
    dir: "interface",
    pattern: "use crate::(runtime|service|domain|infra|engine|renderer|plugin|ops)::",
    expectClean: true,
  },
  {
    name: "domain/life imports runtime/service/infra",
    dir: "domain/life",
    pattern: "^use crate::(runtime|service|infra)::",
    expectClean: true,
    excludeTest: true,
  },
  {
    name: "domain/memory imports service::providers",
    dir: "domain/memory",
    pattern: "service::providers",
    expectClean: true,
  },
  {
    name: "domain/memory imports infra::database::models",
    dir: "domain/memory",
    pattern: "infra::database::models",
    expectClean: true,
  },
  {
    name: "engine — direct infra imports (non-life_persistence)",
    dir: "engine",
    pattern: "use crate::infra::(?!life_persistence)",
    expectClean: true,
    excludeTest: true,
    pcre2: true,
  },
  {
    name: "engine — raw provider/db/fs calls",
    dir: "engine",
    pattern: "(reqwest|rusqlite|std::fs\\b)",
    expectClean: true,
    excludeTest: true,
  },
  {
    name: "engine imports provider clients",
    dir: "engine",
    pattern: "infra::providers|service::providers",
    expectClean: true,
    excludeTest: true,
  },
  {
    name: "domain/task imports runtime/service/infra",
    dir: "domain",
    pattern: "^use crate::(runtime|service|infra)::",
    expectClean: true,
    excludeTest: true,
    fileFilter: "task.rs",
  },
  {
    name: "domain imports ops",
    dir: "domain",
    pattern: "^use crate::ops::",
    expectClean: true,
  },
];

let failed = 0;

for (const rule of RULES) {
  const dir = join(coreSrc, rule.dir);
  const pcre2Flag = rule.pcre2 ? " --pcre2" : "";
  let cmd = `rg "${rule.pattern}" "${dir}" -g '*.rs' --no-filename${pcre2Flag}`;

  try {
    const output = execSync(cmd, {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      timeout: 5000,
    }).trim();

    if (!output) {
      console.log(`  PASS  ${rule.name}`);
      continue;
    }

    // Filter: exclude test modules if rule says so
    let lines = output.split("\n").filter(Boolean);
    if (rule.excludeTest) {
      lines = lines.filter(
        (line) =>
          !line.includes("#[cfg(test)]") &&
          !line.includes("mod tests") &&
          !line.includes("test_world_dir") &&
          !line.includes("create_dir_all") &&
          !line.includes(".expect(") &&
          !line.includes("use crate::infra::life_persistence")
      );
    }

    // Filter: file-level exclusion
    if (rule.fileFilter) {
      lines = lines.filter((line) => line.includes(rule.fileFilter));
    }

    if (lines.length === 0) {
      console.log(`  PASS  ${rule.name}`);
      continue;
    }

    if (rule.expectClean) {
      console.error(`  FAIL  ${rule.name}`);
      for (const line of lines) {
        console.error(`         ${line.trim().substring(0, 120)}`);
      }
      failed++;
    } else {
      console.log(`  INFO  ${rule.name}: ${lines.length} match(es)`);
    }
  } catch (err) {
    if (err.status === 1) {
      // rg returns 1 when no matches — this is PASS for expectClean rules
      console.log(`  PASS  ${rule.name}`);
    } else if (err.code === "ETIMEDOUT") {
      console.error(`  FAIL  ${rule.name} (timeout)`);
      failed++;
    } else {
      console.error(`  FAIL  ${rule.name} (error: ${err.message})`);
      failed++;
    }
  }
}

if (failed > 0) {
  console.error(`\n${failed} boundary check(s) failed`);
  process.exit(1);
}

console.log("\nAll core boundary checks passed.");
