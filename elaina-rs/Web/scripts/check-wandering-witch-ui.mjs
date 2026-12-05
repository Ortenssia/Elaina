import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const webDir = join(dirname(fileURLToPath(import.meta.url)), "..");
const repoDir = join(webDir, "..");

const read = (rel) => readFileSync(join(repoDir, rel), "utf8");

const indexCss = read("Web/src/index.css");
for (const hex of ["#f5f0e8", "#231f27", "#c4a265", "#9e3b49", "#8e526b"]) {
  assert.ok(
    indexCss.toLowerCase().includes(hex),
    `Web/src/index.css must declare Wandering Witch palette color ${hex}`,
  );
}
assert.ok(!/fonts\.googleapis\.com|fonts\.gstatic\.com/i.test(indexCss), "index.css must stay offline/bundled");
const fontSansLine = indexCss.match(/--font-sans:\s*([^;]+);/)?.[1] ?? "";
const fontSerifLine = indexCss.match(/--font-serif:\s*([^;]+);/)?.[1] ?? "";
assert.ok(fontSansLine.length > 0 && !fontSansLine.includes("LXGW WenKai"), "--font-sans must bind geometric sans, not LXGW WenKai");
assert.ok(fontSerifLine.includes("LXGW WenKai"), "--font-serif must bind literary serif LXGW WenKai");

const libRs = read("crates/tauri/src/lib.rs");
assert.ok(libRs.includes("const CLICK_THROUGH_POLL_MS: u64 = 8;"), "click-through poll interval must be 8ms (120Hz)");
assert.ok(libRs.includes("fn compute_prewake_point("), "click-through must define velocity pre-wake helper");
assert.ok(!libRs.includes('Command::new("powershell")'), "collect_system_stats_windows must use native Win32 APIs, not PowerShell");

const wmRs = read("crates/tauri/src/window_manager.rs");
assert.ok(wmRs.includes("DWMWA_CLOAK"), "window_manager.rs must support DWM cloaking");
assert.ok(/fn close_all_windows\([\s\S]*destroy\(\)/.test(wmRs), "close_all_windows must destroy windows on sleep/shutdown");

assert.ok(existsSync(join(webDir, "src/UI/useDirectGpuDrag.ts")), "useDirectGpuDrag.ts must exist");
const stageTsx = read("Web/src/UI/CompanionStage.tsx");
assert.ok(stageTsx.includes("useDirectGpuDrag"), "CompanionStage.tsx must use useDirectGpuDrag");

for (const overlay of [
  "Web/src/UI/SpeechBubble.tsx",
  "Web/src/UI/ChatPanel.tsx",
  "Web/src/UI/ControlBar.tsx",
]) {
  assert.ok(!read(overlay).includes("backdrop-blur-xl"), `${overlay} must not use heavy backdrop-blur-xl on transparent desktop overlay`);
}

console.log("Wandering Witch UI & latency invariants check passed.");
