import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const srcRoot = join(webRoot, "src");
const commandBusPath = join(srcRoot, "Service", "commandBus.ts");

const sourceFiles = [];

const walk = (dir) => {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const fullPath = join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(fullPath);
      continue;
    }
    if (/\.(ts|tsx)$/.test(entry.name)) {
      sourceFiles.push(fullPath);
    }
  }
};

walk(srcRoot);

const violations = [];
for (const file of sourceFiles) {
  const text = readFileSync(file, "utf8");
  const rel = relative(webRoot, file).replaceAll("\\", "/");
  if (file === commandBusPath) {
    continue;
  }

  if (/\binvoke\s*(?:<|\()/.test(text)) {
    violations.push(`${rel} uses direct Tauri invoke instead of commandBus`);
  }
}

if (violations.length > 0) {
  console.error("Protocol boundary check failed:");
  for (const violation of violations) {
    console.error(`- ${violation}`);
  }
  process.exit(1);
}

console.log("Protocol boundary check passed.");
