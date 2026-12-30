import assert from "node:assert/strict";
import { createServer } from "node:http";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gzipSync } from "node:zlib";
import ts from "typescript";
import { launchTestBrowser } from "./lib/playwright-browser.mjs";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const distDir = join(webRoot, "dist");
const fontsDir = resolve(webRoot, "..", "..", "Data", "Fonts");
const vendorPublicDir = join(webRoot, "public", "sandbox", "vendor");
const sandboxHostDistHtml = join(distDir, "sandbox", "host.html");
const sandboxBridgeDistJs = join(distDir, "sandbox", "bridge.js");

const MAX_VENDOR_GZIP_BYTES = 700 * 1024; // Hard budget: <= 700 KB compressed total

const MIME_BY_EXT = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".webp": "image/webp",
};

function transpileTsFile(srcPath, outPath, rewrites = []) {
  let code = ts.transpileModule(readFileSync(srcPath, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText;
  for (const [from, to] of rewrites) {
    code = code.replaceAll(from, to);
  }
  writeFileSync(outPath, code, "utf8");
}

async function runUnitChecks() {
  // 1. Vendor compressed footprint budget (`<= 700 KB` gzipped total)
  const vendorFiles = readdirSync(vendorPublicDir).filter((name) =>
    statSync(join(vendorPublicDir, name)).isFile(),
  );
  const expectedVendors = [
    "jquery.min.js",
    "vue.global.prod.js",
    "lodash.min.js",
    "toastr.min.js",
    "toastr.min.css",
    "js-yaml.min.js",
    "marked.min.js",
    "icons.min.css",
  ];
  for (const reqFile of expectedVendors) {
    assert.ok(vendorFiles.includes(reqFile), `Missing required local sandbox vendor asset: ${reqFile}`);
  }
  let totalVendorGzip = 0;
  for (const file of vendorFiles) {
    const raw = readFileSync(join(vendorPublicDir, file));
    totalVendorGzip += gzipSync(raw, { level: 9 }).length;
  }
  assert.ok(
    totalVendorGzip <= MAX_VENDOR_GZIP_BYTES,
    `Vendor gzip size ${(totalVendorGzip / 1024).toFixed(1)} KB exceeds 700 KB budget`,
  );

  // 2. Built multi-entry sandbox output & zero main-chunk leakage
  assert.ok(statSync(sandboxHostDistHtml).isFile(), "dist/sandbox/host.html must exist after vite build");
  assert.ok(statSync(sandboxBridgeDistJs).isFile(), "dist/sandbox/bridge.js must exist after vite build");
  const distAssetsDir = join(distDir, "assets");
  const mainAssetJs = readdirSync(distAssetsDir).filter((f) => f.endsWith(".js"));
  for (const assetFile of mainAssetJs) {
    const content = readFileSync(join(distAssetsDir, assetFile), "utf8");
    assert.ok(
      !content.includes("bootSandboxHost"),
      `Main bundle chunk ${assetFile} must not bundle sandbox host runtime`,
    );
    assert.ok(
      !content.includes("elaina_sandbox_viewport"),
      `Main bundle chunk ${assetFile} must not bundle sandbox host internals`,
    );
  }

  // 3. Executable unit tests on theaterBridgeHost.ts, proxyRouter.ts, and vendorLoader.ts
  const tempDir = mkdtempSync(join(tmpdir(), "elaina-sandbox-unit-"));
  try {
    writeFileSync(
      join(tempDir, "commandBus.mjs"),
      "export const commandBus = { purgeSandboxProxyCache: async () => 0 };\n",
      "utf8",
    );
    writeFileSync(
      join(tempDir, "theaterApi.mjs"),
      "export const theaterApi = {};\n",
      "utf8",
    );
    writeFileSync(
      join(tempDir, "theaterAmbientAudio.mjs"),
      "export const theaterAmbientAudio = { applySlashBgmDirective: () => {}, playSfx: () => {} };\n",
      "utf8",
    );
    transpileTsFile(
      join(webRoot, "src", "Sandbox", "types.ts"),
      join(tempDir, "types.mjs"),
    );
    transpileTsFile(
      join(webRoot, "src", "Service", "theaterBridgeHost.ts"),
      join(tempDir, "theaterBridgeHost.mjs"),
      [
        ['from "./commandBus"', 'from "./commandBus.mjs"'],
        ['from "./theaterApi"', 'from "./theaterApi.mjs"'],
        ['from "../Sandbox/types"', 'from "./types.mjs"'],
        ['from "../UI/Theater/theaterAmbientAudio"', 'from "./theaterAmbientAudio.mjs"'],
      ],
    );
    transpileTsFile(
      join(webRoot, "src", "Sandbox", "ejsRuntime.ts"),
      join(tempDir, "ejsRuntime.mjs"),
    );
    transpileTsFile(
      join(webRoot, "src", "Sandbox", "presetRuntime.ts"),
      join(tempDir, "presetRuntime.mjs"),
      [['from "./ejsRuntime"', 'from "./ejsRuntime.mjs"']],
    );
    transpileTsFile(
      join(webRoot, "src", "Sandbox", "proxyRouter.ts"),
      join(tempDir, "proxyRouter.mjs"),
    );
    transpileTsFile(
      join(webRoot, "src", "Sandbox", "vendorLoader.ts"),
      join(tempDir, "vendorLoader.mjs"),
    );

    const hostMod = await import(`${pathToFileURL(join(tempDir, "theaterBridgeHost.mjs")).href}?t=${Date.now()}`);
    const presetRtMod = await import(`${pathToFileURL(join(tempDir, "presetRuntime.mjs")).href}?t=${Date.now()}`);
    const proxyMod = await import(`${pathToFileURL(join(tempDir, "proxyRouter.mjs")).href}?t=${Date.now()}`);
    const vendorMod = await import(`${pathToFileURL(join(tempDir, "vendorLoader.mjs")).href}?t=${Date.now()}`);

    // Cross-OS & Android mixed-content origin resolution
    assert.equal(
      hostMod.resolveSandboxOrigin({ protocol: "http:", hostname: "tauri.localhost", origin: "http://tauri.localhost" }).origin,
      "http://elaina-sandbox.localhost",
    );
    assert.equal(
      hostMod.resolveSandboxOrigin({ protocol: "https:", hostname: "tauri.localhost", origin: "https://tauri.localhost" }).origin,
      "https://elaina-sandbox.localhost",
    );
    assert.equal(
      hostMod.resolveSandboxOrigin({ protocol: "tauri:", hostname: "localhost", origin: "tauri://localhost" }).origin,
      "elaina-sandbox://localhost",
    );
    const devEnv = hostMod.resolveSandboxOrigin({
      protocol: "http:",
      hostname: "localhost",
      origin: "http://localhost:1420",
    });
    assert.equal(devEnv.status, "degraded");
    assert.equal(devEnv.isIsolatedOrigin, false);

    // Platform iframe budget
    assert.equal(hostMod.resolveMaxLiveSandboxIframes(1280, "Mozilla/5.0 (Windows NT 10.0)"), 10);
    assert.equal(hostMod.resolveMaxLiveSandboxIframes(390, "Mozilla/5.0 (Linux; Android 14)"), 2);
    assert.equal(hostMod.resolveMaxLiveSandboxIframes(640, "Mozilla/5.0 (Windows NT 10.0)"), 2);

    // Origin & RPC whitelist enforcement
    const winEnv = hostMod.resolveSandboxOrigin({
      protocol: "http:",
      hostname: "tauri.localhost",
      origin: "http://tauri.localhost",
    });
    assert.equal(
      hostMod.validateSandboxMessageEvent(
        {
          origin: "https://evil.example",
          data: { channel: "elaina_sandbox_v1", instanceId: "inst_1", type: "elaina_iframe_height", height: 200 },
        },
        "inst_1",
        winEnv,
      ),
      null,
      "Must reject cross-origin spoofed message",
    );
    assert.equal(
      hostMod.validateSandboxMessageEvent(
        {
          origin: "http://elaina-sandbox.localhost",
          data: { channel: "elaina_sandbox_v1", instanceId: "inst_1", type: "unknown_rpc_action" },
        },
        "inst_1",
        winEnv,
      ),
      null,
      "Must reject non-whitelisted RPC action",
    );
    assert.ok(
      hostMod.validateSandboxMessageEvent(
        {
          origin: "http://elaina-sandbox.localhost",
          data: { channel: "elaina_sandbox_v1", instanceId: "inst_1", type: "elaina_iframe_height", height: 240 },
        },
        "inst_1",
        winEnv,
      ),
      "Must accept origin-pinned whitelisted RPC message",
    );
    assert.equal(
      hostMod.validateSandboxMessageEvent(
        {
          origin: "http://elaina-sandbox.localhost",
          data: {
            channel: "elaina_sandbox_v1",
            instanceId: "inst_1",
            type: "elaina_sandbox_rpc_request",
            requestId: "r1",
            method: "arbitrary.exec",
            params: {},
          },
        },
        "inst_1",
        winEnv,
      ),
      null,
      "Must reject non-whitelisted JSON-RPC method",
    );
    assert.ok(
      hostMod.validateSandboxMessageEvent(
        {
          origin: "http://elaina-sandbox.localhost",
          data: {
            channel: "elaina_sandbox_v1",
            instanceId: "inst_1",
            type: "elaina_sandbox_rpc_request",
            requestId: "r2",
            method: "lorebook.batch",
            params: { ops: [] },
          },
        },
        "inst_1",
        winEnv,
      ),
      "Must accept whitelisted coarse-grained lorebook.batch JSON-RPC request",
    );
    assert.ok(
      hostMod.validateSandboxMessageEvent(
        {
          origin: "http://elaina-sandbox.localhost",
          data: {
            channel: "elaina_sandbox_v1",
            instanceId: "inst_1",
            type: "elaina_sandbox_rpc_request",
            requestId: "r3",
            method: "preset.load",
            params: { name: "命定之诗" },
          },
        },
        "inst_1",
        winEnv,
      ),
      "Must accept whitelisted preset.load JSON-RPC request",
    );
    assert.ok(
      hostMod.validateSandboxMessageEvent(
        {
          origin: "http://elaina-sandbox.localhost",
          data: {
            channel: "elaina_sandbox_v1",
            instanceId: "inst_1",
            type: "elaina_prompt_injections_updated",
            sessionId: "sess_1",
            widgetId: "w_1",
            injections: [],
          },
        },
        "inst_1",
        winEnv,
      ),
      "Must accept whitelisted elaina_prompt_injections_updated message",
    );

    // SPreset applyChatSquash with separateChatHistory, prefixSystem, suffixSystem,
    // conditionalTag, squashedPostScript, and multimodal content array preservation
    const squashReq = {
      messages: [
        { role: "system", content: "SYS_RULES [[SQUASH_ON]]" },
        {
          role: "user",
          content: [
            { type: "text", text: "你好，看这张图" },
            { type: "image_url", image_url: { url: "data:image/png;base64,AA==" } },
          ],
        },
        { role: "assistant", content: "我看到了。" },
      ],
    };
    presetRtMod.applyChatSquash(squashReq, {
      enabled: true,
      role: "user",
      separateChatHistory: true,
      prefixSystem: "<SYS>",
      suffixSystem: "</SYS>",
      userPrefix: "<U>",
      userSuffix: "</U>",
      charPrefix: "<A>",
      charSuffix: "</A>",
      conditionalEnabled: true,
      conditionalTag: "[[SQUASH_ON]]",
      squashedPostScriptEnable: true,
      squashedPostScript: "POST_NOTE",
      squashedPostScriptRole: "assistant",
    });
    assert.ok(
      squashReq.messages.length >= 2,
      `separateChatHistory + squashedPostScript must produce >=2 messages, got: ${JSON.stringify(squashReq.messages)}`,
    );
    const serializedSquash = JSON.stringify(squashReq.messages);
    assert.ok(!serializedSquash.includes("[[SQUASH_ON]]"), "conditionalTag must be stripped after matching");
    assert.ok(serializedSquash.includes("<SYS>SYS_RULES"), "prefixSystem must wrap system text");
    assert.ok(serializedSquash.includes("</SYS>"), "suffixSystem must wrap system text");
    assert.ok(serializedSquash.includes("data:image/png;base64,AA=="), "applyChatSquash must preserve multimodal image_url parts");
    assert.ok(
      squashReq.messages.some((m) => m.role === "assistant" && String(m.content).includes("POST_NOTE")),
      `squashedPostScript must append assistant postscript message, got: ${JSON.stringify(squashReq.messages)}`,
    );
    // Conditional tag mismatch must skip squashing completely
    const skipSquashReq = {
      messages: [
        { role: "system", content: "NO_TAG_HERE" },
        { role: "user", content: "Hello" },
      ],
    };
    presetRtMod.applyChatSquash(skipSquashReq, {
      enabled: true,
      conditionalEnabled: true,
      conditionalTag: "[[MUST_EXIST]]",
    });
    assert.equal(skipSquashReq.messages.length, 2, "Missing conditionalTag must leave messages untouched");

    // Proxy URL rewriting & CDN -> local vendor redirection
    const vueRewrite = proxyMod.rewriteSandboxResourceUrl(
      "https://cdn.jsdelivr.net/npm/vue@3/dist/vue.global.prod.js",
      { proxyAvailable: true, vendorBasePath: "/vendor" },
    );
    assert.equal(vueRewrite.url, "/vendor/vue.global.prod.js");
    assert.equal(vueRewrite.matchedVendor, "vue");
    assert.equal(vueRewrite.proxied, false);

    const remoteRewrite = proxyMod.rewriteSandboxResourceUrl(
      "https://example.com/cards/panel.html",
      { proxyAvailable: true, vendorBasePath: "/vendor" },
    );
    assert.equal(remoteRewrite.url, "/proxy?url=https%3A%2F%2Fexample.com%2Fcards%2Fpanel.html");
    assert.equal(remoteRewrite.proxied, true);

    // Lazy vendor detection
    assert.deepEqual(vendorMod.detectRequiredVendors("<div>Plain HTML</div>", []), []);
    assert.deepEqual(
      vendorMod.detectRequiredVendors('<i class="fas fa-heart"></i><div id="app"></div>', [
        "const app = Vue.createApp({}); $('#app').text('ok');",
      ]).sort(),
      ["icons", "jquery", "vue"],
    );

    // Bundle V Unit Replay: stuffed-thinking recovery, <｜end▁of▁thinking｜> split, draft suppression,
    // real <summary>/<comment> foldouts, and identical statusWidgets deduplication
    transpileTsFile(
      join(webRoot, "src", "UI", "Theater", "renderers", "theaterDisplayRegex.ts"),
      join(tempDir, "theaterDisplayRegex.mjs"),
    );
    transpileTsFile(
      join(webRoot, "src", "UI", "Theater", "theaterRichText.ts"),
      join(tempDir, "theaterRichText.mjs"),
      [['from "./renderers/theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"']],
    );
    transpileTsFile(
      join(webRoot, "src", "UI", "Theater", "renderers", "theaterTurnPipeline.ts"),
      join(tempDir, "theaterTurnPipeline.mjs"),
      [
        ['from "../theaterRichText"', 'from "./theaterRichText.mjs"'],
        ['from "./theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"'],
      ],
    );
    transpileTsFile(
      join(webRoot, "src", "UI", "Theater", "renderers", "tavernCompatPipeline.ts"),
      join(tempDir, "tavernCompatPipeline.mjs"),
      [
        ['from "../theaterRichText"', 'from "./theaterRichText.mjs"'],
        ['from "./theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"'],
        ['from "./theaterTurnPipeline"', 'from "./theaterTurnPipeline.mjs"'],
      ],
    );
    const richModV = await import(`${pathToFileURL(join(tempDir, "theaterRichText.mjs")).href}?t=${Date.now()}`);
    const turnPipeModV = await import(`${pathToFileURL(join(tempDir, "theaterTurnPipeline.mjs")).href}?t=${Date.now()}`);
    const compatModV = await import(`${pathToFileURL(join(tempDir, "tavernCompatPipeline.mjs")).href}?t=${Date.now()}`);

    const syntheticStatusScript = {
      id: "rx_status_dup_v",
      name: "状态栏占位符",
      enabled: true,
      markdownOnly: true,
      promptOnly: false,
      placement: ["ai_output"],
      findRegex: "/<StatusPlaceHolderImpl\\s*\\/?>/gi",
      replaceString: '<div class="gf-card"><div>STATUS_PANEL_OK</div></div>',
    };
    const syntheticStuffedRaw = [
      "<think_nya>",
      "内部推演草稿：先试写一段开头，不要直接输出。",
      "<game>草稿：这里只是试写占位（描写雾气）</game>",
      "<summary>...</summary>",
      "<｜end▁of▁thinking｜>",
      "<game>",
      "灰雾漫过维多利亚式的阁楼窗棂，铜铃发出一声轻响。",
      "<StatusPlaceHolderImpl/>",
      "<StatusPlaceHolderImpl/>",
      "</game>",
      "<summary>傍晚六时，在灰雾阁楼收到神秘委托信。</summary>",
      "<comment>下一幕将前往钟楼档案馆调查线索。</comment>",
      "</think_nya>",
    ].join("\n");
    const synthPrepared = compatModV.prepareTavernCompatPageContent({
      rawSource: syntheticStuffedRaw,
      scripts: [syntheticStatusScript],
      statData: { hp: 100 },
    });
    assert.ok(!synthPrepared.prose.includes("<｜end▁of▁thinking｜>"), "Synthetic replay must not leak <｜end▁of▁thinking｜>");
    assert.ok(!synthPrepared.prose.includes("试写占位"), "Synthetic replay must suppress draft leak");
    assert.ok(synthPrepared.prose.includes("灰雾漫过维多利亚式的阁楼窗棂"), "Synthetic replay must keep final narrative prose");
    assert.equal(synthPrepared.statusWidgets.length, 1, "Synthetic replay must deduplicate duplicate status widgets to 1");
    assert.equal(
      (synthPrepared.presetMetaNotes ?? []).filter((n) => n.label === "本幕小结" && n.content.includes("神秘委托信")).length,
      1,
      "Synthetic TavernCompat replay must extract 1 real summary meta note",
    );
    assert.equal(
      (synthPrepared.presetMetaNotes ?? []).filter((n) => n.label === "作者附注" && n.content.includes("钟楼档案馆")).length,
      1,
      "Synthetic TavernCompat replay must extract 1 real comment meta note",
    );
    assert.ok(
      (synthPrepared.thinkingText ?? "").includes("内部推演草稿"),
      "Synthetic replay must recover full thinking block",
    );
    const synthGrimoire = richModV.extractTheaterStatusBlocks(syntheticStuffedRaw, "auto", false, [syntheticStatusScript]);
    assert.equal(
      (synthGrimoire.presetMetaNotes ?? []).filter((n) => n.label === "本幕小结" && n.content.includes("神秘委托信")).length,
      1,
      "Synthetic Grimoire replay must extract 1 real summary meta note",
    );
    assert.equal(
      (synthGrimoire.presetMetaNotes ?? []).filter((n) => n.label === "作者附注" && n.content.includes("钟楼档案馆")).length,
      1,
      "Synthetic Grimoire replay must extract 1 real comment meta note",
    );

    // Real Data/Theater/sessions/theater_1798287929814_178.json node 1 replay (when present in workspace)
    const realSession178Path = resolve(webRoot, "..", "..", "Data", "Theater", "sessions", "theater_1798287929814_178.json");
    if (existsSync(realSession178Path)) {
      const sess178 = JSON.parse(readFileSync(realSession178Path, "utf8"));
      const node1 = sess178.storyNodes?.[1];
      assert.ok(node1?.stageTurn?.rawOutput, "178.json node 1 must have stageTurn.rawOutput");
      const card178Path = resolve(webRoot, "..", "..", "Data", "Theater", "cards", `${sess178.cardId}.json`);
      const card178 = existsSync(card178Path) ? JSON.parse(readFileSync(card178Path, "utf8")) : null;
      const realCanonical = turnPipeModV.buildCanonicalTheaterTurn({
        pipeline: "tavern_compat",
        rawSource: node1.stageTurn.rawOutput,
        externalThinkingText: node1.stageTurn.thinkingText ?? "",
        scripts: card178?.regexScripts ?? [],
        statData: node1.statData ?? null,
        isStreaming: false,
      });
      const realPrepared = realCanonical.tavernCompatPage ?? realCanonical;
      const healedThinking = realCanonical.thinkingText ?? "";
      assert.ok(
        !realPrepared.prose.includes("<｜end▁of▁thinking｜>") && !realPrepared.prose.includes("<|end_of_thinking|>"),
        "178.json node 1 prose must have 0 <｜end▁of▁thinking｜> leaks",
      );
      assert.ok(
        !/(?:^|\n)\s*(?:草稿|初稿|试写)[:：]/.test(realPrepared.prose),
        "178.json node 1 prose must have 0 draft leaks",
      );
      assert.equal(
        realPrepared.statusWidgets.length,
        1,
        `178.json node 1 must render exactly 1 deduplicated status widget, got ${realPrepared.statusWidgets.length}`,
      );
      const realSummaries = (realPrepared.presetMetaNotes ?? []).filter((n) => n.label === "本幕小结");
      const realComments = (realPrepared.presetMetaNotes ?? []).filter((n) => n.label === "作者附注");
      assert.equal(
        realSummaries.length,
        1,
        `178.json node 1 must extract 1 real summary meta note, got ${realSummaries.length}`,
      );
      assert.equal(
        realComments.length,
        1,
        `178.json node 1 must extract 1 real comment meta note, got ${realComments.length}`,
      );
      assert.ok(
        healedThinking.length >= (node1.stageTurn.thinkingText?.length ?? 0) && healedThinking.length > 4000,
        `178.json node 1 must recover full thinking text (got ${healedThinking.length} chars, stored was ${node1.stageTurn.thinkingText?.length ?? 0})`,
      );
    }

    console.log(
      `Sandbox unit & budget checks passed (local vendor gzip: ${(totalVendorGzip / 1024).toFixed(1)} KB / 700 KB).`,
    );
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
}

async function runPlaywrightSandboxChecks() {
  const proxyRequests = [];
  const vendorRequests = [];
  const fontRequests = [];
  const ttfFallbackRequests = [];

  // Serve built dist/* and Data/Fonts/*.woff2 on 127.0.0.1 with mock /proxy endpoint
  const server = createServer((req, res) => {
    const reqUrl = new URL(req.url || "/", "http://127.0.0.1");
    if (reqUrl.pathname === "/harness.html") {
      res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
      res.end("<!doctype html><html><body style='margin:0'><div id='mount'></div></body></html>");
      return;
    }
    if (reqUrl.pathname.startsWith("/fonts/")) {
      const rel = decodeURIComponent(reqUrl.pathname.slice("/fonts/".length));
      fontRequests.push(rel);
      if (rel.toLowerCase().endsWith(".ttf")) {
        ttfFallbackRequests.push(rel);
        res.writeHead(410, { "Content-Type": "text/plain" });
        res.end("TTF fallback intentionally disabled in WOFF2 smoke test");
        return;
      }
      const fontPath = resolve(fontsDir, rel);
      if (fontPath.startsWith(fontsDir)) {
        try {
          const buf = readFileSync(fontPath);
          const mime = MIME_BY_EXT[extname(fontPath).toLowerCase()] || "application/octet-stream";
          res.writeHead(200, {
            "Content-Type": mime,
            "Access-Control-Allow-Origin": "*",
            "Cache-Control": "public, max-age=86400",
          });
          res.end(buf);
          return;
        } catch {
          // fall through to 404
        }
      }
      res.writeHead(404, { "Content-Type": "text/plain" });
      res.end(`Font not found: ${rel}`);
      return;
    }
    if (reqUrl.pathname === "/mock-gallery/cg_smile.png") {
      // Valid 1x1 transparent PNG
      const png1x1 = Buffer.from(
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
        "base64",
      );
      res.writeHead(200, {
        "Content-Type": "image/png",
        "Access-Control-Allow-Origin": "*",
      });
      res.end(png1x1);
      return;
    }
    if (reqUrl.pathname === "/mock-tts/silent.wav") {
      // Valid 2.0-second 8 kHz 16-bit mono PCM silent WAV for deterministic TheaterReader playback tests
      const sampleRate = 8000;
      const numSamples = sampleRate * 2;
      const dataSize = numSamples * 2;
      const buf = Buffer.alloc(44 + dataSize);
      buf.write("RIFF", 0);
      buf.writeUInt32LE(36 + dataSize, 4);
      buf.write("WAVE", 8);
      buf.write("fmt ", 12);
      buf.writeUInt32LE(16, 16);
      buf.writeUInt16LE(1, 20);
      buf.writeUInt16LE(1, 22);
      buf.writeUInt32LE(sampleRate, 24);
      buf.writeUInt32LE(sampleRate * 2, 28);
      buf.writeUInt16LE(2, 32);
      buf.writeUInt16LE(16, 34);
      buf.write("data", 36);
      buf.writeUInt32LE(dataSize, 40);
      res.writeHead(200, {
        "Content-Type": "audio/wav",
        "Access-Control-Allow-Origin": "*",
      });
      res.end(buf);
      return;
    }
    if (reqUrl.pathname === "/proxy") {
      const target = reqUrl.searchParams.get("url") || "";
      proxyRequests.push(target);
      if (target.includes("remote-panel.html")) {
        res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
        res.end('<div id="remote-ok">Remote Panel OK</div><script>window.__remoteExecuted = true;</script>');
        return;
      }
      res.writeHead(404, { "Content-Type": "text/plain" });
      res.end("Not mocked");
      return;
    }

    let filePath = null;
    if (reqUrl.pathname === "/" || reqUrl.pathname === "/index.html") {
      filePath = join(distDir, "index.html");
    } else if (reqUrl.pathname === "/host.html" || reqUrl.pathname === "/sandbox/host.html") {
      filePath = sandboxHostDistHtml;
    } else if (reqUrl.pathname === "/sandbox/bridge.js" || reqUrl.pathname === "/bridge.js") {
      filePath = sandboxBridgeDistJs;
    } else if (reqUrl.pathname.startsWith("/vendor/") || reqUrl.pathname.startsWith("/sandbox/vendor/")) {
      const rel = reqUrl.pathname.replace(/^\/(?:sandbox\/)?vendor\//, "");
      vendorRequests.push(rel);
      filePath = resolve(distDir, "sandbox", "vendor", rel);
    } else if (reqUrl.pathname.startsWith("/assets/")) {
      filePath = resolve(distDir, reqUrl.pathname.slice(1));
    }

    if (filePath && filePath.startsWith(distDir)) {
      try {
        const buf = readFileSync(filePath);
        const mime = MIME_BY_EXT[extname(filePath).toLowerCase()] || "application/octet-stream";
        res.writeHead(200, {
          "Content-Type": mime,
          "Access-Control-Allow-Origin": "*",
          "Cache-Control": "public, max-age=31536000, immutable",
        });
        res.end(buf);
        return;
      } catch {
        // fall through to 404
      }
    }
    res.writeHead(404, { "Content-Type": "text/plain" });
    res.end(`Not found: ${reqUrl.pathname}`);
  });

  await new Promise((resolveListen) => server.listen(0, "127.0.0.1", resolveListen));
  const address = server.address();
  const baseUrl = `http://127.0.0.1:${address.port}`;

  const browser = await launchTestBrowser();
  try {
    const context = await browser.newContext({ viewport: { width: 390, height: 844 } });
    const page = await context.newPage();
    await page.goto(`${baseUrl}/harness.html`);

    const seed = {
      statData: { hp: 88, location: "港湾钟楼" },
      variables: { mood: "calm" },
      chatMessages: [
        {
          message_id: 0,
          name: "伊蕾娜",
          role: "assistant",
          is_user: false,
          message: "你好。",
          data: { stat_data: { hp: 88 } },
        },
      ],
      currentMessageId: 0,
      lastMessageId: 0,
      personaName: "旅人",
      charData: { name: "伊蕾娜", description: "", personality: "", scenario: "", first_mes: "" },
    };

    // Helper inside harness to mount a sandbox iframe and wait for diagnostics + rendered selector
    const runScenario = async (instanceId, html, waitSelector, opts = {}) => {
      const scenarioSeed = opts.seedOverride ? { ...seed, ...opts.seedOverride } : seed;
      const waitForHealthPhase = opts.waitForHealthPhase || null;
      return await page.evaluate(
        ({
          baseUrl: b,
          instanceId: id,
          html: cardHtml,
          seed: s,
          waitSelector: sel,
          waitForHealthPhase: healthPhase,
        }) => {
          return new Promise((resolveScenario, rejectScenario) => {
            const timeout = setTimeout(
              () => rejectScenario(new Error(`Timeout waiting for scenario ${id}`)),
              10000,
            );
            const mount = document.getElementById("mount");
            mount.innerHTML = "";
            const iframe = document.createElement("iframe");
            iframe.style.width = "100%";
            iframe.style.height = "300px";
            iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

            let lastDiagnostics = null;
            let lastHealth = null;
            let tauriLeak = null;
            let lastHeight = 0;
            const rpcCalls = [];

            const onMsg = (ev) => {
              const d = ev.data;
              if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
              if (d.type === "elaina_sandbox_ready") {
                tauriLeak = d.tauriLeakDetected;
                iframe.contentWindow.postMessage(
                  {
                    channel: "elaina_sandbox_v1",
                    instanceId: id,
                    type: "elaina_sandbox_mount",
                    html: cardHtml,
                    seed: s,
                    proxyAvailable: true,
                    vendorBasePath: "/vendor",
                  },
                  b,
                );
              } else if (d.type === "elaina_iframe_height") {
                lastHeight = d.height;
              } else if (d.type === "elaina_sandbox_diagnostics") {
                lastDiagnostics = d.diagnostics;
              } else if (d.type === "elaina_sandbox_health") {
                lastHealth = d.health;
              } else if (d.type === "elaina_sandbox_rpc_request") {
                rpcCalls.push({ method: d.method, params: d.params });
                let result = { results: [] };
                if (d.method === "lorebook.batch") {
                  result = { results: [{ primary: "旅途设定集", additional: ["支线补遗"] }] };
                } else if (d.method === "slash.exec") {
                  result = { pipeOutput: "SLASH_PIPE_OK" };
                }
                iframe.contentWindow.postMessage(
                  {
                    channel: "elaina_sandbox_v1",
                    instanceId: id,
                    type: "elaina_sandbox_rpc_response",
                    requestId: d.requestId,
                    ok: true,
                    result,
                  },
                  b,
                );
                if (d.method === "slash.exec") {
                  iframe.contentWindow.postMessage(
                    {
                      channel: "elaina_sandbox_v1",
                      instanceId: id,
                      type: "elaina_sandbox_host_event",
                      eventName: "generation_ended",
                      payload: { turnId: "t_99" },
                    },
                    b,
                  );
                }
              }
            };
            window.addEventListener("message", onMsg);
            mount.appendChild(iframe);

            const poll = setInterval(() => {
              try {
                const doc = iframe.contentDocument;
                if (!doc) return;
                const el = sel ? doc.querySelector(sel) : doc.querySelector("#elaina-sandbox-root");
                const healthSatisfied =
                  !healthPhase || (lastHealth && (lastHealth.phase === healthPhase || healthPhase === "any"));
                const domSatisfied = healthPhase
                  ? Boolean(lastDiagnostics && healthSatisfied)
                  : Boolean(el && el.textContent && el.textContent.trim().length > 0 && lastDiagnostics);
                if (domSatisfied) {
                  clearInterval(poll);
                  clearTimeout(timeout);
                  window.removeEventListener("message", onMsg);
                  const bodyStyle = doc.body ? iframe.contentWindow.getComputedStyle(doc.body) : null;
                  const bodyBg = bodyStyle
                    ? bodyStyle.backgroundImage !== "none"
                      ? bodyStyle.backgroundImage
                      : bodyStyle.backgroundColor
                    : "";
                  resolveScenario({
                    text: el?.textContent?.trim() || "",
                    tauriLeak,
                    lastHeight,
                    bodyBg,
                    diagnostics: lastDiagnostics,
                    health: lastHealth,
                    rpcCalls,
                    docOverflowX: doc.documentElement.scrollWidth > doc.documentElement.clientWidth,
                    leakedGlobal: Boolean(iframe.contentWindow.__previousTurnLeak),
                  });
                }
              } catch {
                // ignore until ready
              }
            }, 35);
          });
        },
        { baseUrl, instanceId, html, seed: scenarioSeed, waitSelector, waitForHealthPhase },
      );
    };

    // Scenario A: Plain card -> zero vendors loaded, zero Tauri leak, narrow-screen wide table contained
    vendorRequests.length = 0;
    const plainRes = await runScenario(
      "sc_plain",
      '<div id="plain-box" style="width:900px">Plain Card Wide Content</div>',
      "#plain-box",
    );
    assert.equal(plainRes.tauriLeak, false, "Sandbox must never expose __TAURI_INTERNALS__");
    assert.deepEqual(vendorRequests, [], "Plain card must load 0 local vendor scripts");
    assert.equal(plainRes.diagnostics.loadedVendors.length, 0);

    // Scenario B: Vue 3 + jQuery + $.load(/proxy) + missing API Proxy diagnostics
    vendorRequests.length = 0;
    proxyRequests.length = 0;
    const heavyHtml = `
      <div id="vue-app">{{ label }} - HP {{ hp }}</div>
      <div id="remote-slot"></div>
      <script>
        TavernHelper.someUnsupportedExtensionMethod("x");
        const stat = TavernHelper.getVariables().stat_data;
        Vue.createApp({
          data() { return { label: "Vue3Mounted", hp: stat.hp }; }
        }).mount("#vue-app");
        $("#remote-slot").load("https://example.com/remote-panel.html");
      </script>
    `;
    const heavyRes = await runScenario("sc_heavy", heavyHtml, "#remote-ok");
    assert.equal(heavyRes.tauriLeak, false);
    assert.equal(heavyRes.text, "Remote Panel OK");
    assert.ok(
      vendorRequests.includes("vue.global.prod.js") && vendorRequests.includes("jquery.min.js"),
      `Expected lazy local Vue + jQuery vendor loads, got: ${vendorRequests.join(", ")}`,
    );
    assert.ok(
      !vendorRequests.includes("lodash.min.js") && !vendorRequests.includes("marked.min.js"),
      "Unreferenced vendors (lodash, marked) must NOT be loaded",
    );
    assert.ok(
      proxyRequests.includes("https://example.com/remote-panel.html"),
      `Expected $.load to route through GET /proxy, got: ${proxyRequests.join(", ")}`,
    );
    assert.ok(
      heavyRes.diagnostics.missingApis.includes("TavernHelper.someUnsupportedExtensionMethod"),
      `Expected Proxy diagnostics to capture missing API, got: ${JSON.stringify(heavyRes.diagnostics)}`,
    );

    // Scenario C: 20 simulated turn reloads verify clean deterministic teardown (no leaked globals/intervals)
    for (let turn = 1; turn <= 20; turn++) {
      const turnRes = await runScenario(
        `sc_turn_${turn}`,
        `<div id="turn-out"></div><script>
          const leaked = Boolean(window.__turnMarker);
          window.__turnMarker = ${turn};
          setInterval(() => {}, 50);
          document.getElementById("turn-out").textContent = leaked ? "LEAKED" : "TURN_${turn}_CLEAN";
        </script>`,
        "#turn-out",
      );
      assert.equal(turnRes.text, `TURN_${turn}_CLEAN`, `Turn ${turn} must start with clean JS realm`);
    }

    // Scenario D: Stage 3 JSON-RPC round-trip (`getCharWorldbookNames` + `triggerSlash`) & live host event bus
    const rpcRes = await runScenario(
      "sc_rpc_events",
      `<div id="rpc-out"></div>
      <script>
        (async () => {
          let hostEventSeen = "";
          TavernHelper.eventOn(window.tavern_events.GENERATION_ENDED, (payload) => {
            hostEventSeen = payload && payload.turnId ? payload.turnId : "seen";
            const el = document.getElementById("rpc-out");
            if (el && el.dataset.rpcDone) {
              el.textContent = el.dataset.rpcDone + "|" + hostEventSeen;
            }
          });
          const names = await TavernHelper.getCharWorldbookNames();
          const slashOut = await TavernHelper.triggerSlash("/echo ok");
          const el = document.getElementById("rpc-out");
          el.dataset.rpcDone = names.primary + ":" + slashOut;
          if (hostEventSeen) {
            el.textContent = el.dataset.rpcDone + "|" + hostEventSeen;
          }
        })();
      </script>`,
      "#rpc-out",
    );
    assert.equal(
      rpcRes.text,
      "旅途设定集:SLASH_PIPE_OK|t_99",
      "Sandbox JSON-RPC round-trip and host event delivery must succeed end-to-end",
    );

    // Scenario E (Route A Gate): Vue 3 + Zod v4 (`z.z`, `.prefault()`, `.catch()`, `.transform()`) + waitGlobalInitialized('Mvu') + errorCatched
    const zodVueRes = await runScenario(
      "sc_zod_vue",
      `<div id="zv-app">{{ title }}|{{ score }}|{{ mvuReady }}</div>
      <script>
        (async () => {
          await waitGlobalInitialized("Mvu");
          const schema = z.z.object({
            title: z.z.string().prefault("默认契约"),
            score: z.z.coerce.number().transform((n) => _.clamp(n, 0, 100)).prefault(42),
          }).prefault({});
          const parsed = errorCatched(() => schema.parse({ score: "180" }))();
          Vue.createApp({
            data() {
              return { title: parsed.title, score: parsed.score, mvuReady: Mvu.isMvuAvailable() };
            }
          }).mount("#zv-app");
        })();
      </script>`,
      "#zv-app",
      { waitForHealthPhase: "early" },
    );
    assert.equal(zodVueRes.text, "默认契约|100|true");
    assert.deepEqual(zodVueRes.diagnostics.scriptErrors, []);
    assert.deepEqual(zodVueRes.diagnostics.missingApis, []);
    assert.equal(zodVueRes.health.emptyRender, false);

    // Scenario F (Route A Gate): Dark full-bleed background preserved + `min-height: 100vh` clamp prevents whitespace runaway
    const darkClampRes = await runScenario(
      "sc_dark_clamp",
      `<style>
        body { background: linear-gradient(135deg, rgb(5, 6, 12), rgb(21, 26, 46)); min-height: 100vh; color: #fff; }
        .card { padding: 18px; }
      </style>
      <div class="card" id="dark-ok">Dark Theme Preserved</div>`,
      "#dark-ok",
    );
    assert.ok(
      darkClampRes.bodyBg.includes("linear-gradient"),
      `Card dark background must not be clobbered to transparent, got: ${darkClampRes.bodyBg}`,
    );
    assert.ok(
      darkClampRes.lastHeight > 20 && darkClampRes.lastHeight < 400,
      `min-height: 100vh clamp must prevent oversized blank height, got: ${darkClampRes.lastHeight}`,
    );

    // Scenario G (Route A Gate): Synchronous worldbook names + updateWorldbookWith + swipe_id opening switch
    const wbSwipeRes = await runScenario(
      "sc_wb_swipe",
      `<div id="wb-out"></div>
      <script>
        (async () => {
          const charWb = TavernHelper.getCharWorldbookNames();
          const allWbs = TavernHelper.getWorldbookNames();
          await TavernHelper.updateWorldbookWith(charWb.primary, (entries) => entries);
          await TavernHelper.setChatMessages([{ message_id: 0, swipe_id: 1 }]);
          document.getElementById("wb-out").textContent = charWb.primary + "|" + allWbs.join(",");
        })();
      </script>`,
      "#wb-out",
      {
        seedOverride: {
          charWorldbookNames: { primary: "潮见市设定集", additional: [] },
          worldbookNames: ["潮见市设定集", "通用规则"],
        },
      },
    );
    assert.equal(wbSwipeRes.text, "潮见市设定集|潮见市设定集,通用规则");
    assert.deepEqual(wbSwipeRes.diagnostics.missingApis, []);
    assert.ok(
      wbSwipeRes.rpcCalls.some(
        (c) =>
          c.method === "messages.batch" &&
          Array.isArray(c.params?.ops) &&
          c.params.ops[0]?.swipeId === 1,
      ),
      "setChatMessages swipe_id must forward swipeId to messages.batch RPC",
    );

    // Scenario H (Route A Gate): Broken empty-render widget emits health probe signal for automatic circuit-breaker
    const brokenRes = await runScenario(
      "sc_broken_health",
      `<div id="broken-root"></div>
      <script>
        throw new Error("Simulated fatal card crash");
      </script>`,
      null,
      { waitForHealthPhase: "any" },
    );
    assert.ok(
      brokenRes.health && brokenRes.health.scriptErrorCount > 0 && brokenRes.health.emptyRender === true,
      `Broken empty widget must emit scriptErrorCount>0 and emptyRender=true for circuit breaker, got: ${JSON.stringify(brokenRes.health)}`,
    );

    // Scenario I (Route A Gate): Extended JS-Slash-Runner safe contract helpers never throw or pollute missingApis
    const safeExtrasRes = await runScenario(
      "sc_safe_extras",
      `<div id="extras-out"></div>
      <script>
        const a = getAudioList("bgm");
        const p = getPresetNames();
        const b = getScriptButtons();
        const id = getIframeName();
        lucide.createIcons();
        eventClearAll();
        document.getElementById("extras-out").textContent = [
          Array.isArray(a),
          Array.isArray(p),
          Array.isArray(b),
          Boolean(id),
        ].join(":");
      </script>`,
      "#extras-out",
    );
    assert.equal(safeExtrasRes.text, "true:true:true:true");
    assert.deepEqual(safeExtrasRes.diagnostics.scriptErrors, []);
    assert.deepEqual(safeExtrasRes.diagnostics.missingApis, []);

    // Scenario J (Route A Gate): Synchronous object mutation in `{ type: "global" }` + immediate eventEmit readback (e.g. portrait version switcher)
    const syncGlobalObjRes = await runScenario(
      "sc_sync_global_obj",
      `<div id="sync-obj-out"></div>
      <script>
        eventOn("portrait_versions_changed", () => {
          const v = getVariables({ type: "global" });
          const cfg = v.portrait_versions;
          document.getElementById("sync-obj-out").textContent =
            cfg && typeof cfg === "object"
              ? cfg.defaultVersion + ":" + (cfg.characters && cfg.characters["许风灵"])
              : "CORRUPTED:" + String(cfg);
        });
        updateVariablesWith((vars) => {
          vars.portrait_versions = { defaultVersion: 2, characters: { "许风灵": 2 } };
          return vars;
        }, { type: "global" });
        eventEmit("portrait_versions_changed");
      </script>`,
      "#sync-obj-out",
    );
    assert.equal(
      syncGlobalObjRes.text,
      "2:2",
      `Global variable object must stay structured & synchronously visible to immediate eventEmit, got: ${syncGlobalObjRes.text}`,
    );

    // Scenario K: WOFF2 font loading inside sandbox/host.html with 0 `.ttf` fallback requests across A-K
    await runScenario(
      "sc_woff2_fonts",
      `<div id="font-probe">
        <span style="font-family:'LXGW WenKai';font-weight:400">文楷常规测试</span>
        <span style="font-family:'LXGW WenKai';font-weight:500">文楷中等测试</span>
        <span style="font-family:'Cinzel Decorative';font-weight:700">CAPUT VII</span>
        <span style="font-family:'Ma Shan Zheng';font-weight:400">马善政书法</span>
      </div>`,
      "#font-probe",
    );
    const sandboxFontsStatus = await page.evaluate(async () => {
      const iframe = document.querySelector("#mount iframe");
      const doc = iframe?.contentDocument;
      if (!doc) throw new Error("Missing sandbox iframe document");
      await Promise.all([
        doc.fonts.load('400 16px "LXGW WenKai"', "文楷常规"),
        doc.fonts.load('500 16px "LXGW WenKai"', "文楷中等"),
        doc.fonts.load('700 16px "Cinzel Decorative"', "CAPUT"),
        doc.fonts.load('400 16px "Ma Shan Zheng"', "马善政"),
      ]);
      await doc.fonts.ready;
      return Array.from(doc.fonts).map((f) => ({
        family: f.family.replace(/^["']|["']$/g, ""),
        weight: String(f.weight),
        status: f.status,
      }));
    });
    const hasLoadedFace = (list, family, weight) =>
      list.some((f) => f.family === family && f.weight === weight && f.status === "loaded");
    assert.ok(
      hasLoadedFace(sandboxFontsStatus, "LXGW WenKai", "400"),
      `Expected LXGW WenKai 400 loaded in host.html, got: ${JSON.stringify(sandboxFontsStatus)}`,
    );
    assert.ok(
      hasLoadedFace(sandboxFontsStatus, "LXGW WenKai", "500"),
      `Expected LXGW WenKai 500 loaded in host.html, got: ${JSON.stringify(sandboxFontsStatus)}`,
    );
    assert.ok(
      hasLoadedFace(sandboxFontsStatus, "Cinzel Decorative", "700"),
      `Expected Cinzel Decorative 700 loaded in host.html, got: ${JSON.stringify(sandboxFontsStatus)}`,
    );
    assert.ok(
      hasLoadedFace(sandboxFontsStatus, "Ma Shan Zheng", "400"),
      `Expected Ma Shan Zheng 400 loaded in host.html, got: ${JSON.stringify(sandboxFontsStatus)}`,
    );
    assert.deepEqual(
      ttfFallbackRequests,
      [],
      `WOFF2 load in host.html must trigger 0 .ttf requests, got: ${ttfFallbackRequests.join(", ")}`,
    );
    for (const expectedWoff2 of [
      "LXGWWenKai-Regular.woff2",
      "LXGWWenKai-Medium.woff2",
      "CinzelDecorative-Bold.woff2",
      "MaShanZheng-Regular.woff2",
    ]) {
      assert.ok(
        fontRequests.includes(expectedWoff2),
        `Expected ${expectedWoff2} to be requested on /fonts/*, got: ${fontRequests.join(", ")}`,
      );
    }

    // Scenario N: Full-screen `position: fixed` card modal inside an auto-height (3000px) iframe is
    // pinned to the host-reported visible slice, then restored once the whole iframe fits.
    const overlayRes = await page.evaluate(
      ({ b }) =>
        new Promise((resolveN, rejectN) => {
          const id = "scenario_n_fixed_overlay";
          const timer = setTimeout(() => rejectN(new Error("Timeout waiting for Scenario N")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const scroller = document.createElement("div");
          scroller.style.cssText = "height:600px;overflow-y:auto;";
          const iframe = document.createElement("iframe");
          iframe.style.cssText = "display:block;width:100%;height:3000px;border:0;";
          iframe.src = `${b}/host.html?id=${id}&parentOrigin=${encodeURIComponent(b)}`;
          scroller.appendChild(iframe);
          mount.appendChild(scroller);
          const post = (msg) => iframe.contentWindow.postMessage({ channel: "elaina_sandbox_v1", instanceId: id, ...msg }, b);
          const cardHtml =
            '<style>.gallery{height:2900px}.modal{display:none;position:fixed;z-index:9999;left:0;top:0;width:100%;height:100%;' +
            'background:rgba(0,0,0,.92);justify-content:center;align-items:center}.modal.show{display:flex}' +
            '.modal canvas{width:200px;height:2000px;max-height:75vh}</style>' +
            '<div class="gallery"><button id="open">open</button></div>' +
            '<div class="modal" id="modal"><canvas id="big" width="20" height="200"></canvas></div>' +
            "<script>document.getElementById('open').addEventListener('click',()=>document.getElementById('modal').classList.add('show'));</" +
            "script>";
          const wait = (ms) => new Promise((r) => setTimeout(r, ms));
          window.addEventListener("message", async function onMsg(ev) {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id || d.type !== "elaina_sandbox_ready") return;
            window.removeEventListener("message", onMsg);
            post({ type: "elaina_sandbox_mount", html: cardHtml, seed: {}, proxyAvailable: false, vendorBasePath: "/vendor" });
            try {
              const doc = iframe.contentDocument;
              for (let i = 0; i < 100 && !doc.getElementById("open"); i++) await wait(30);
              scroller.scrollTop = 1200;
              post({ type: "elaina_sandbox_visible_viewport", top: 1200, height: 600 });
              doc.getElementById("open").click();
              await wait(450);
              const modal = doc.getElementById("modal");
              const mr = modal.getBoundingClientRect();
              const ir = doc.getElementById("big").getBoundingClientRect();
              const pinned = {
                attr: modal.getAttribute("data-elaina-pinned-overlay"),
                top: Math.round(mr.top),
                height: Math.round(mr.height),
                imgTop: Math.round(ir.top),
                imgBottom: Math.round(ir.bottom),
              };
              post({ type: "elaina_sandbox_visible_viewport", top: 0, height: 3000 });
              await wait(450);
              const restored = {
                attr: modal.getAttribute("data-elaina-pinned-overlay"),
                height: Math.round(modal.getBoundingClientRect().height),
                inlineTop: modal.style.top,
              };
              // Verify sandbox iframe suppresses default browser context menu & emits elaina_sandbox_contextmenu
              let ctxMsg = null;
              const onCtx = (e) => {
                if (e.data?.channel === "elaina_sandbox_v1" && e.data?.instanceId === id && e.data?.type === "elaina_sandbox_contextmenu") {
                  ctxMsg = e.data;
                }
              };
              window.addEventListener("message", onCtx);
              const btn = doc.getElementById("open");
              const normalCtxEv = new iframe.contentWindow.MouseEvent("contextmenu", {
                bubbles: true,
                cancelable: true,
                clientX: 42,
                clientY: 88,
              });
              btn.dispatchEvent(normalCtxEv);
              const shiftCtxEv = new iframe.contentWindow.MouseEvent("contextmenu", {
                bubbles: true,
                cancelable: true,
                shiftKey: true,
                clientX: 42,
                clientY: 88,
              });
              btn.dispatchEvent(shiftCtxEv);
              await wait(80);
              window.removeEventListener("message", onCtx);
              clearTimeout(timer);
              resolveN({
                pinned,
                restored,
                ctx: {
                  normalPrevented: normalCtxEv.defaultPrevented,
                  shiftPrevented: shiftCtxEv.defaultPrevented,
                  msg: ctxMsg,
                },
              });
            } catch (err) {
              clearTimeout(timer);
              rejectN(err);
            }
          });
        }),
      { b: baseUrl },
    );
    assert.equal(overlayRes.pinned.attr, "1", `Fixed overlay must be pinned: ${JSON.stringify(overlayRes)}`);
    assert.ok(
      overlayRes.pinned.top === 1200 &&
        overlayRes.pinned.height === 600 &&
        overlayRes.pinned.imgTop >= 1200 &&
        overlayRes.pinned.imgBottom <= 1800,
      `Pinned overlay and its image must sit inside the visible slice 1200..1800, got: ${JSON.stringify(overlayRes)}`,
    );
    assert.ok(
      overlayRes.restored.attr === "1" && overlayRes.restored.height >= 2900 && overlayRes.restored.inlineTop === "",
      `Overlay must restore scroll-pin inline overrides while keeping safe-bounds clamping active when the iframe fits the visible area, got: ${JSON.stringify(overlayRes)}`,
    );
    assert.ok(
      overlayRes.ctx.normalPrevented === true &&
        overlayRes.ctx.shiftPrevented === false &&
        overlayRes.ctx.msg?.type === "elaina_sandbox_contextmenu" &&
        overlayRes.ctx.msg?.clientX === 42 &&
        overlayRes.ctx.msg?.clientY === 88,
      `Sandbox iframe must suppress native contextmenu (except Shift+Right-Click) and emit elaina_sandbox_contextmenu, got: ${JSON.stringify(overlayRes.ctx)}`,
    );

    // Scenario O (Plans A/B/C): `--elaina-stage-vh` scales to `~884px` when `stageHeight=900`
    // (no `-72px` ratchet to `460px`, no `700px` cap) and stabilizes without height oscillation.
    const stageVhRes = await page.evaluate(
      ({ b }) =>
        new Promise((resolveO, rejectO) => {
          const id = "scenario_o_stage_vh";
          const timer = setTimeout(() => rejectO(new Error("Timeout waiting for Scenario O")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.style.cssText = "display:block;width:960px;height:160px;border:0;";
          iframe.src = `${b}/host.html?id=${id}&parentOrigin=${encodeURIComponent(b)}`;
          mount.appendChild(iframe);
          const heights = [];
          const post = (msg) =>
            iframe.contentWindow.postMessage({ channel: "elaina_sandbox_v1", instanceId: id, ...msg }, b);
          const cardHtml =
            "<style>.vh-shell { height: 100vh; background: #161822; color: #fff; }</style>" +
            '<div id="vh-shell" class="vh-shell">Stage VH 900</div>';
          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              post({ type: "elaina_sandbox_visible_viewport", top: 0, height: 900, stageHeight: 900 });
              post({ type: "elaina_sandbox_mount", html: cardHtml, seed: {}, proxyAvailable: false, vendorBasePath: "/vendor" });
            } else if (d.type === "elaina_iframe_height") {
              const h = Math.round(d.height);
              heights.push(h);
              iframe.style.height = `${h}px`;
            }
          };
          window.addEventListener("message", onMsg);
          setTimeout(() => {
            // Re-send stageHeight=900 after initial settle to prove zero downward ratchet
            post({ type: "elaina_sandbox_visible_viewport", top: 0, height: 900, stageHeight: 900 });
          }, 250);
          setTimeout(() => {
            clearTimeout(timer);
            window.removeEventListener("message", onMsg);
            const doc = iframe.contentDocument;
            const stageVhVar = doc?.documentElement.style.getPropertyValue("--elaina-stage-vh") || "";
            const shellH = doc?.getElementById("vh-shell")?.getBoundingClientRect().height || 0;
            resolveO({
              stageVhVar,
              shellH: Math.round(shellH),
              lastHeight: heights[heights.length - 1] || 0,
              heightCount: heights.length,
              tailSpread: heights.length >= 2 ? Math.abs(heights[heights.length - 1] - heights[heights.length - 2]) : 0,
            });
          }, 700);
        }),
      { b: baseUrl },
    );
    assert.equal(
      stageVhRes.stageVhVar,
      "884px",
      `--elaina-stage-vh must resolve to 884px (900 - 16) with no 700px cap or 460px ratchet, got: ${JSON.stringify(stageVhRes)}`,
    );
    assert.ok(
      stageVhRes.shellH >= 870 && stageVhRes.shellH <= 900 && stageVhRes.lastHeight >= 870 && stageVhRes.lastHeight <= 910,
      `100vh shell must render and report ~884px height, got: ${JSON.stringify(stageVhRes)}`,
    );
    assert.ok(
      stageVhRes.heightCount <= 12 && stageVhRes.tailSpread <= 4,
      `100vh shell must converge cleanly without oscillation, got: ${JSON.stringify(stageVhRes)}`,
    );

    // Scenario P (Plans A/B/C): Fixed-viewport app, height:100% root chain, document.body-appended
    // modal, min-height:100vh tall card (>1 screen), and CSS custom property `--app-h: 100vh`.
    const runViewportCase = async (caseId, cardHtml, stageHeight = 900) =>
      page.evaluate(
        ({ b, id, html, sh }) =>
          new Promise((resolveCase, rejectCase) => {
            const timer = setTimeout(() => rejectCase(new Error(`Timeout waiting for ${id}`)), 10000);
            const mount = document.getElementById("mount");
            mount.innerHTML = "";
            const iframe = document.createElement("iframe");
            iframe.style.cssText = "display:block;width:960px;height:160px;border:0;";
            iframe.src = `${b}/host.html?id=${id}&parentOrigin=${encodeURIComponent(b)}`;
            mount.appendChild(iframe);
            const heights = [];
            const post = (msg) =>
              iframe.contentWindow.postMessage({ channel: "elaina_sandbox_v1", instanceId: id, ...msg }, b);
            const onMsg = (ev) => {
              const d = ev.data;
              if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
              if (d.type === "elaina_sandbox_ready") {
                post({ type: "elaina_sandbox_visible_viewport", top: 0, height: sh, stageHeight: sh });
                post({ type: "elaina_sandbox_mount", html, seed: {}, proxyAvailable: false, vendorBasePath: "/vendor" });
              } else if (d.type === "elaina_iframe_height") {
                const h = Math.round(d.height);
                heights.push(h);
                iframe.style.height = `${h}px`;
              }
            };
            window.addEventListener("message", onMsg);
            setTimeout(() => {
              clearTimeout(timer);
              window.removeEventListener("message", onMsg);
              const doc = iframe.contentDocument;
              const probe = doc?.getElementById("probe");
              const probeH = probe ? Math.round(probe.getBoundingClientRect().height) : 0;
              resolveCase({
                lastHeight: heights[heights.length - 1] || 0,
                heightCount: heights.length,
                tailSpread: heights.length >= 2 ? Math.abs(heights[heights.length - 1] - heights[heights.length - 2]) : 0,
                probeH,
              });
            }, 650);
          }),
        { b: baseUrl, id: caseId, html: cardHtml, sh: stageHeight },
      );

    const p1FixedApp = await runViewportCase(
      "scenario_p1_fixed_app",
      '<style>#probe{position:fixed;inset:0;background:#111;color:#fff;padding:16px}</style><div id="probe">Fixed Fullscreen App</div>',
      900,
    );
    assert.ok(
      p1FixedApp.lastHeight >= 860 && p1FixedApp.lastHeight <= 920 && p1FixedApp.heightCount <= 12,
      `P1 position:fixed;inset:0 app must expand to ~884px without collapsing to 160px or oscillating, got: ${JSON.stringify(p1FixedApp)}`,
    );

    const p2PctChain = await runViewportCase(
      "scenario_p2_pct_height",
      '<style>html,body,#probe{height:100%;margin:0}#probe{display:flex;align-items:center;justify-content:center;background:#1a1d2b;color:#fff}</style><div id="probe">Percent Height App</div>',
      900,
    );
    assert.ok(
      p2PctChain.lastHeight >= 860 && p2PctChain.lastHeight <= 920 && p2PctChain.heightCount <= 12,
      `P2 height:100% root chain must promote to ~884px without collapsing to 160px, got: ${JSON.stringify(p2PctChain)}`,
    );

    const p3BodyPortal = await runViewportCase(
      "scenario_p3_body_portal",
      '<div style="height:120px">Base Root</div><script>const m=document.createElement("div");m.id="probe";m.style.cssText="height:540px;background:#222;color:#fff";m.textContent="Body Portal";document.body.appendChild(m);</script>',
      900,
    );
    assert.ok(
      p3BodyPortal.lastHeight >= 640 && p3BodyPortal.probeH >= 530,
      `P3 document.body-appended portal must be included in reportHeight(), got: ${JSON.stringify(p3BodyPortal)}`,
    );

    const p4TallMinVh = await runViewportCase(
      "scenario_p4_tall_min_vh",
      '<div id="probe" style="min-height:100vh"><div style="height:1420px">Tall Multi-Screen Card</div></div>',
      900,
    );
    assert.ok(
      p4TallMinVh.lastHeight >= 1400 && p4TallMinVh.probeH >= 1400,
      `P4 min-height:100vh tall card (>1 screen) must grow naturally past 1400px, got: ${JSON.stringify(p4TallMinVh)}`,
    );

    const p5CustomPropVh = await runViewportCase(
      "scenario_p5_var_vh",
      '<style>:root{--app-h:100vh}#probe{height:var(--app-h);background:#1b2330;color:#fff}</style><div id="probe">Custom Prop 100vh</div>',
      900,
    );
    assert.ok(
      p5CustomPropVh.probeH >= 870 && p5CustomPropVh.probeH <= 900 && p5CustomPropVh.lastHeight >= 870 && p5CustomPropVh.lastHeight <= 910,
      `P5 CSS custom property --app-h:100vh must rewrite against --elaina-stage-vh (~884px), got: ${JSON.stringify(p5CustomPropVh)}`,
    );

    // Scenario Q (Fix Bundles 1 & 2): Mvu.parseMessage + delta_data, extended zodShim + parseAsync,
    // real formatAsTavernRegexedString, and injectPrompts / setExtensionPrompt host emission.
    const bundleQRes = await page.evaluate(
      ({ b }) =>
        new Promise((resolveQ, rejectQ) => {
          const id = "scenario_q_mvu_zod_regex_inject";
          const timer = setTimeout(() => rejectQ(new Error("Timeout waiting for Scenario Q")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.style.cssText = "display:block;width:900px;height:240px;border:0;";
          iframe.src = `${b}/host.html?id=${id}&parentOrigin=${encodeURIComponent(b)}`;
          mount.appendChild(iframe);

          const emittedInjections = [];
          const rpcCalls = [];
          const qSeed = {
            statData: { hp: [100, "生命值"], mood: "calm" },
            previousStatData: { hp: [80, "生命值"], mood: "tense" },
            variables: {},
            charVars: { bond: "high" },
            globalWorldbookNames: ["全局设定集"],
            tavernRegexes: [
              {
                id: "rx_fmt_1",
                script_name: "格式替换",
                enabled: true,
                disabled: false,
                find_regex: "/\\[TAG:([^\\]]+)\\]/g",
                replace_string: "«{{match}}::$1»",
                placement: [2],
                markdown_only: true,
                prompt_only: false,
                trim_strings: ["NOISE_"],
              },
            ],
            memoryTables: [
              {
                id: "tbl_npc",
                name: "人物档案",
                columns: ["姓名", "好感"],
                rows: [["伊蕾娜", "88"]],
              },
            ],
            quickReplySets: [
              {
                name: "战斗快捷",
                entries: [{ label: "拔剑", message: "/send 拔出佩剑", preventAutoExecute: false }],
              },
            ],
            chatMessages: [
              { message_id: 0, name: "伊蕾娜", role: "assistant", is_user: false, message: "开场一", swipes: ["开场一", "开场二"], swipe_id: 0, data: { stat_data: { hp: [100, "生命值"] } } },
            ],
            currentMessageId: 0,
            lastMessageId: 0,
            personaName: "旅人",
            charData: { name: "伊蕾娜", description: "", personality: "", scenario: "", first_mes: "开场一" },
          };

          const cardHtml = `<div id="q-out"></div>
          <script>
            (async () => {
              // 1. Mvu.parseMessage (<UpdateVariable> + <JSONPatch> + _.set + tuple preservation) + delta_data
              const rawMsg = [
                "战斗结束。",
                "<UpdateVariable>",
                '<JSONPatch>[{"op":"replace","path":"/hp","value":75}]</JSONPatch>',
                "_.set('location', '钟楼');",
                "</UpdateVariable>",
              ].join("\\n");
              const mvuParsed = await Mvu.parseMessage(rawMsg, {
                stat_data: { hp: [100, "生命值"], location: "广场" },
              });
              const mvuSnap = Mvu.getMvuData({ type: "message", message_id: 0 });

              // 2. zodShim extended types (z.map, z.set, .catchall, .email, .startsWith) + async parseAsync
              const extSchema = z.object({
                email: z.string().email().startsWith("elaina"),
                tags: z.set(z.string()).min(1),
                scores: z.map(z.string(), z.number()),
              }).catchall(z.number()).refine(async (v) => {
                await Promise.resolve();
                return v.scores.get("magic") === 99;
              }, "async magic check failed");
              const asyncRes = await extSchema.parseAsync({
                email: "elaina@witch.example",
                tags: new Set(["travel"]),
                scores: new Map([["magic", 99]]),
                extraBonus: 7,
              });

              // 3. Real formatAsTavernRegexedString
              const regexed = TavernHelper.formatAsTavernRegexedString(
                "前文 [TAG:NOISE_星屑] 后文",
                "ai_output",
                "display",
              );

              // 4. injectPrompts + setExtensionPrompt emitting elaina_prompt_injections_updated
              await TavernHelper.injectPrompts([
                { id: "inj_custom", content: "保持冷静语气", position: "in_chat", depth: 3, role: "system" },
              ]);
              SillyTavern.getContext().setExtensionPrompt("ext_note", "扩展备注", 1, 2, false, 0);

              // 5. charVars, rotateChatMessage, rebindCharWorldbooks, setLorebookSettings, loadPreset,
              //    AudioManager/sfx, QuickReply, window.stMemoryEnhancement
              const charBefore = TavernHelper.getVariables({ type: "character" });
              await TavernHelper.updateVariablesWith((v) => { v.bond = "bonded"; return v; }, { type: "character" });
              const charAfter = TavernHelper.getVariables({ type: "character" });
              const globalWbs = TavernHelper.getGlobalWorldbookNames();
              await TavernHelper.rotateChatMessage(0, "next");
              await TavernHelper.rebindCharWorldbooks({ primary: "新世界书", additional: ["附卷"] });
              await TavernHelper.setLorebookSettings({ scan_depth: 6, recursive: true });
              const lbSettings = TavernHelper.getLorebookSettings();
              await TavernHelper.loadPreset("命定之诗");
              const sfxOk = Boolean(window.AudioManager && typeof window.AudioManager.playSfx === "function");
              TavernHelper.playAudio("sfx", { url: "/mock-tts/silent.wav" });
              const qrSets = window.QuickReply.getQuickReplySets();
              const qrList = window.QuickReply.list();
              const memAvail = window.stMemoryEnhancement.isAvailable();
              const memTables = window.stMemoryEnhancement.getTables();
              const memMd = window.stMemoryEnhancement.exportToText();

              document.getElementById("q-out").textContent = JSON.stringify({
                mvuHp: mvuParsed && mvuParsed.stat_data && mvuParsed.stat_data.hp,
                mvuLoc: mvuParsed && mvuParsed.stat_data && mvuParsed.stat_data.location,
                mvuDeltaKeys: mvuParsed && mvuParsed.delta_data ? Object.keys(mvuParsed.delta_data) : [],
                snapDeltaKeys: mvuSnap && mvuSnap.delta_data ? Object.keys(mvuSnap.delta_data) : [],
                zodOk: asyncRes.email === "elaina@witch.example" && asyncRes.extraBonus === 7 && asyncRes.tags.has("travel"),
                regexed,
                charBondBefore: charBefore.bond,
                charBondAfter: charAfter.bond,
                globalWbs,
                lbScanDepth: lbSettings && lbSettings.scan_depth,
                sfxOk,
                qrSetCount: qrSets.length,
                qrFirstLabel: qrList[0] && qrList[0].label,
                memAvail,
                memTableCount: memTables.length,
                memHasElaina: memMd.includes("伊蕾娜"),
              });
            })().catch((e) => {
              document.getElementById("q-out").textContent = "ERR:" + String(e && e.message ? e.message : e);
            });
          </script>`;

          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_mount", html: cardHtml, seed: qSeed, proxyAvailable: false, vendorBasePath: "/vendor" },
                b,
              );
            } else if (d.type === "elaina_prompt_injections_updated") {
              emittedInjections.push(d.injections);
            } else if (d.type === "elaina_sandbox_rpc_request") {
              rpcCalls.push({ method: d.method, params: d.params });
              let result = { ok: true, results: [] };
              if (d.method === "variables.batch") {
                result = { ok: true, charVars: { bond: "bonded" }, results: [{ ok: true }] };
              } else if (d.method === "messages.batch") {
                result = { ok: true, results: [{ ok: true, swipe_id: 1, message: "开场二", swipes: ["开场一", "开场二"] }] };
              } else if (d.method === "lorebook.batch") {
                result = { ok: true, results: [{ ok: true }] };
              } else if (d.method === "preset.load") {
                result = { ok: true, loaded: d.params?.name || "" };
              }
              iframe.contentWindow.postMessage(
                { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_rpc_response", requestId: d.requestId, ok: true, result },
                b,
              );
            }
          };
          window.addEventListener("message", onMsg);

          const poll = setInterval(() => {
            const txt = iframe.contentDocument?.getElementById("q-out")?.textContent?.trim();
            if (txt) {
              clearInterval(poll);
              clearTimeout(timer);
              window.removeEventListener("message", onMsg);
              resolveQ({ txt, emittedInjections, rpcCalls });
            }
          }, 35);
        }),
      { b: baseUrl },
    );
    assert.ok(!bundleQRes.txt.startsWith("ERR:"), `Scenario Q script error: ${bundleQRes.txt}`);
    const qData = JSON.parse(bundleQRes.txt);
    assert.deepEqual(qData.mvuHp, [75, "生命值"], `Mvu.parseMessage must preserve [val, desc] tuple: ${JSON.stringify(qData)}`);
    assert.equal(qData.mvuLoc, "钟楼", `Mvu.parseMessage must execute _.set(): ${JSON.stringify(qData)}`);
    assert.ok(qData.mvuDeltaKeys.includes("hp") && qData.mvuDeltaKeys.includes("location"), `Mvu.parseMessage must compute non-empty delta_data: ${JSON.stringify(qData)}`);
    assert.ok(qData.snapDeltaKeys.includes("hp"), `Mvu.getMvuData must expose non-empty delta_data from previousStatData: ${JSON.stringify(qData)}`);
    assert.equal(qData.zodOk, true, `zodShim extended types + async parseAsync must succeed: ${JSON.stringify(qData)}`);
    assert.ok(
      qData.regexed.includes("星屑") && !qData.regexed.includes("NOISE_") && qData.regexed.includes("«"),
      `formatAsTavernRegexedString must execute seed.tavernRegexes with trim_strings & {{match}}, got: ${qData.regexed}`,
    );
    assert.equal(qData.charBondBefore, "high");
    assert.equal(qData.charBondAfter, "bonded");
    assert.deepEqual(qData.globalWbs, ["全局设定集"]);
    assert.equal(qData.lbScanDepth, 6);
    assert.equal(qData.sfxOk, true);
    assert.equal(qData.qrSetCount, 1);
    assert.equal(qData.qrFirstLabel, "拔剑");
    assert.equal(qData.memAvail, true);
    assert.equal(qData.memTableCount, 1);
    assert.equal(qData.memHasElaina, true);
    const lastInj = bundleQRes.emittedInjections[bundleQRes.emittedInjections.length - 1] || [];
    assert.ok(
      lastInj.some((x) => x.id === "inj_custom" && x.position === "in_chat" && x.depth === 3 && x.role === "system"),
      `injectPrompts must emit elaina_prompt_injections_updated with preserved position/depth/role, got: ${JSON.stringify(lastInj)}`,
    );
    assert.ok(
      lastInj.some((x) => x.id === "ext_note" && x.depth === 2),
      `setExtensionPrompt must also emit elaina_prompt_injections_updated, got: ${JSON.stringify(lastInj)}`,
    );
    assert.ok(
      bundleQRes.rpcCalls.some((c) => c.method === "messages.batch" && c.params?.ops?.some((o) => o.op === "rotate")),
      `rotateChatMessage must dispatch messages.batch rotate op, got: ${JSON.stringify(bundleQRes.rpcCalls)}`,
    );
    assert.ok(
      bundleQRes.rpcCalls.some((c) => c.method === "lorebook.batch" && c.params?.ops?.some((o) => o.op === "rebind_char_worldbooks")),
      `rebindCharWorldbooks must dispatch lorebook.batch rebind_char_worldbooks op, got: ${JSON.stringify(bundleQRes.rpcCalls)}`,
    );
    assert.ok(
      bundleQRes.rpcCalls.some((c) => c.method === "preset.load" && c.params?.name === "命定之诗"),
      `loadPreset must dispatch preset.load RPC, got: ${JSON.stringify(bundleQRes.rpcCalls)}`,
    );

    // Scenario L: Real built split TheaterWindow interactive smoke test (15 modules + App.tsx WOFF2)
    fontRequests.length = 0;
    ttfFallbackRequests.length = 0;
    const appContext = await browser.newContext({ viewport: { width: 1280, height: 860 } });
    const appPage = await appContext.newPage();
    await appPage.route("https://example.com/**", (route) => route.abort("failed"));
    const pageErrors = [];
    appPage.on("pageerror", (err) => pageErrors.push(String(err)));

    await appPage.addInitScript(
      ({ base }) => {
        const counters = {
          sparksCalls: 0,
          sendCalls: 0,
          cancelCalls: 0,
          minimizeCalls: 0,
          toggleMaxCalls: 0,
          slimStateCalls: 0,
          getCardCalls: 0,
          ttsSynthesizeCalls: 0,
          ttsVoicesCalls: 0,
          ttsProviders: [],
          ttsSpeeds: [],
          ttsCalls: [],
          inFlightIndexTts: 0,
          maxConcurrentIndexTts: 0,
          createdAudios: [],
        };
        const NativeAudio = window.Audio;
        window.Audio = function TrackedAudio(src) {
          const inst = new NativeAudio(src);
          counters.createdAudios.push(inst);
          return inst;
        };
        window.Audio.prototype = NativeAudio.prototype;
        let windowMaximized = false;
        let pendingSendResolver = null;
        window.__theaterSmokeCounters = counters;

        const roseRaw = [
          "夜风拂过，她轻声道：「我们走吧。」",
          "",
          "",
          "",
          "灯火映在青石板上，脚步声渐渐远去。\n![微笑立绘](cg_smile.png)",
          "",
          "<details>",
          "<summary>状态栏</summary>",
          '<div style="padding:6px 8px;border-radius:6px;background:rgba(255,240,245,.9)"><span>⏳ 时间：<span style="color:#614652">深夜</span></span></div>',
          "</details>",
          "```html",
          "<style>.rose-card{background:#FFF7FA;border:1px solid #FF85B3;--accent-color:#EC4899;padding:8px;border-radius:8px;color:#831843}</style>",
          '<div class="rose-card"><img src="https://example.com/missing-avatar.png" width="80" height="80" /><span>玫瑰状态栏</span></div>',
          "<script>TavernHelper.smokeUnsupportedMethod();</script>",
          "```",
        ].join("\n");

        const cyberRaw = [
          "全息终端闪烁着微光，她抬眼望向数据幕墙。雨滴敲打着高空玻璃，霓虹灯在远处轻轻摇曳。",
          "",
          "「别动……让我再看一会儿。」「你耳朵怎么红成这样了？」",
          "```html",
          "<style>.hud-root{background:#0B1020;border:1px solid #00E5FF;--theme-accent:#06B6D4;color:#E2E8F0;padding:10px;border-radius:8px}</style>",
          '<div class="hud-root" style="background:#0F172A">SYSTEM ONLINE</div>',
          "```",
        ].join("\n");

        const mkSession = (id, cardId, title, turnId, rawOutput, statData = null) => {
          const turn = {
            id: turnId,
            role: "stage",
            rawOutput,
            ...(statData ? { statData } : {}),
            beats: [
              {
                schemaId: "elaina.stage_beat.v1",
                sequence: 1,
                surface: "theater",
                speakerId: title,
                displayText: rawOutput,
                speechText: "",
                speechLanguage: "zh",
                emotion: "gentle",
                motion: "none",
                pauseAfterMs: 0,
                camera: "focus_speaker",
                finalBeat: true,
              },
            ],
            suggestedActions: ["默认选项一"],
            metrics: {
              provider: "openai",
              model: "claude-sonnet-4",
              promptTokens: 33200,
              completionTokens: 2540,
              cachedTokens: 31208,
              cacheHitRatio: 0.94,
              ttftMs: 420,
              totalMs: 1800,
              tps: 48.2,
              usageEstimated: false,
            },
            createdAt: "2026-12-24T00:00:00Z",
          };
          const rootNode = {
            id: `${turnId}_root`,
            parentId: null,
            userInput: null,
            stageTurn: turn,
            createdAt: "2026-12-24T00:00:00Z",
          };
          const childNode = {
            id: `${turnId}_n2`,
            parentId: rootNode.id,
            userInput: "继续往前走",
            stageTurn: turn,
            createdAt: "2026-12-24T00:01:00Z",
          };
          return {
            id,
            title,
            cardId,
            memoryScope: "isolated",
            flowbackOptIn: false,
            worldbookIds: [],
            turns: [
              { id: `${turnId}_u1`, role: "user", userInput: "继续往前走", beats: [], createdAt: "2026-12-24T00:01:00Z" },
              turn,
            ],
            storyNodes: [rootNode, childNode],
            activeLeafId: childNode.id,
            presetId: "preset_meow",
            variables: {},
            chronicles: [],
            memoryTables: [],
            streamOutput: true,
            updatedAt: "2026-12-24T00:01:00Z",
          };
        };

        const sessRose = mkSession("sess_rose", "card_rose", "蔷薇少女", "turn_rose_2", roseRaw);
        const sessCyber = (() => {
          const baseSess = mkSession("sess_cyber", "card_cyber", "赛博终端", "turn_cyber_10", cyberRaw, {
            赛博档案: {
              同步率: "88/100",
              状态: "在线",
              系统备注: "神经链路稳定运行中，当前核心模块保持低功耗巡检状态。",
            },
          });
          // Build 9 historical floors + 1 active leaf (10 pages total) to exercise the 6-floor stream history window
          const nodes = [];
          const turns = [];
          let prevId = null;
          for (let i = 1; i <= 9; i++) {
            const histTurn = {
              id: `turn_cyber_h${i}`,
              role: "stage",
              rawOutput: `历史巡检记录第 ${i} 幕：霓虹雨滴敲打着高空玻璃幕墙。`,
              beats: [
                {
                  schemaId: "elaina.stage_beat.v1",
                  sequence: 1,
                  surface: "theater",
                  speakerId: "赛博终端",
                  displayText: `历史巡检记录第 ${i} 幕：霓虹雨滴敲打着高空玻璃幕墙。`,
                  speechText: "",
                  speechLanguage: "zh",
                  emotion: "gentle",
                  motion: "none",
                  pauseAfterMs: 0,
                  camera: "focus_speaker",
                  finalBeat: true,
                },
              ],
              suggestedActions: [],
              createdAt: `2026-12-24T00:00:0${i}Z`,
            };
            const nid = `turn_cyber_node_${i}`;
            nodes.push({
              id: nid,
              parentId: prevId,
              userInput: i === 1 ? null : `巡检指令 ${i}`,
              stageTurn: histTurn,
              createdAt: `2026-12-24T00:00:0${i}Z`,
            });
            if (i > 1) {
              turns.push({
                id: `turn_cyber_u${i}`,
                role: "user",
                userInput: `巡检指令 ${i}`,
                beats: [],
                createdAt: `2026-12-24T00:00:0${i}Z`,
              });
            }
            turns.push(histTurn);
            prevId = nid;
          }
          const leafNode = {
            id: "turn_cyber_10_leaf",
            parentId: prevId,
            userInput: "继续往前走",
            stageTurn: baseSess.storyNodes[1].stageTurn,
            createdAt: "2026-12-24T00:01:00Z",
          };
          nodes.push(leafNode);
          turns.push({
            id: "turn_cyber_u10",
            role: "user",
            userInput: "继续往前走",
            beats: [],
            createdAt: "2026-12-24T00:01:00Z",
          });
          turns.push(leafNode.stageTurn);
          return {
            ...baseSess,
            turns,
            storyNodes: nodes,
            activeLeafId: leafNode.id,
          };
        })();
        const sessionsById = { sess_rose: sessRose, sess_cyber: sessCyber };

        const fullCardsById = {
          card_rose: {
            id: "card_rose",
            name: "蔷薇少女",
            description: "玫瑰庄园测试卡",
            personality: "",
            scenario: "",
            firstMes: roseRaw,
            alternateGreetings: [],
            tags: [],
            visualKind: "avatar",
            expressionSprites: {},
            lorebook: [],
            regexScripts: [
              {
                id: "rx_cyber_status",
                name: "赛博状态栏",
                findRegex: "/<StatusPlaceHolderImpl\\s*\\/?>/gi",
                replaceString:
                  "<style>.cyber-hud{background:#0B1020;color:#E2E8F0;padding:8px;border:1px solid #06B6D4;border-radius:6px}</style><div class='cyber-hud'>CYBER NATIVE STATUS HUD</div>",
                enabled: true,
                markdownOnly: true,
                promptOnly: false,
                placement: ["ai_output"],
              },
            ],
            preferredRenderMode: "tavern_compat",
            isSummary: false,
            lorebookCount: 0,
            regexCount: 1,
            tavernHelperScriptCount: 0,
            alternateGreetingCount: 0,
            hasTavernFrontend: true,
            summaryPreview: "玫瑰庄园测试卡",
          },
          card_cyber: {
            id: "card_cyber",
            name: "赛博终端",
            description: "暗黑赛博测试卡",
            personality: "",
            scenario: "",
            firstMes: cyberRaw,
            alternateGreetings: [],
            tags: [],
            visualKind: "avatar",
            expressionSprites: {},
            lorebook: [],
            regexScripts: [
              {
                id: "rx_cyber_status",
                name: "赛博状态栏",
                findRegex: "/<StatusPlaceHolderImpl\\s*\\/?>/gi",
                replaceString:
                  "<style>.cyber-hud{background:#0B1020;color:#E2E8F0;padding:8px;border:1px solid #06B6D4;border-radius:6px}</style><div class='cyber-hud'>CYBER NATIVE STATUS HUD</div>",
                enabled: true,
                markdownOnly: true,
                promptOnly: false,
                placement: ["ai_output"],
              },
            ],
            preferredRenderMode: "tavern_compat",
            isSummary: false,
            lorebookCount: 7,
            regexCount: 1,
            tavernHelperScriptCount: 0,
            alternateGreetingCount: 0,
            hasTavernFrontend: true,
            summaryPreview: "暗黑赛博测试卡",
          },
        };

        const toSlimCard = (card) => ({
          ...card,
          description: "",
          personality: "",
          scenario: "",
          firstMes: "",
          alternateGreetings: [],
          lorebook: [],
          regexScripts: [],
          tavernHelperScripts: [],
          isSummary: true,
        });

        const stateSnapshot = {
          cards: [fullCardsById.card_rose, fullCardsById.card_cyber],
          sessions: [
            {
              id: "sess_rose",
              title: "蔷薇少女",
              cardId: "card_rose",
              memoryScope: "isolated",
              flowbackOptIn: false,
              worldbookIds: [],
              turnCount: 2,
              updatedAt: "2026-12-24T00:01:00Z",
            },
            {
              id: "sess_cyber",
              title: "赛博终端",
              cardId: "card_cyber",
              memoryScope: "isolated",
              flowbackOptIn: false,
              worldbookIds: [],
              turnCount: 2,
              updatedAt: "2026-12-24T00:00:00Z",
            },
          ],
          activeSessionId: "sess_rose",
          activePresetId: "preset_meow",
          presets: [
            {
              id: "preset_transam",
              name: "TRANS-AM-v1.4.1.2",
              description: "测试预设 A",
              outputMode: "direct_narrative",
              sampling: { temperature: 0.9, topP: 0.95, maxTokens: 65536, frequencyPenalty: 0, presencePenalty: 0 },
              prompts: [{ id: "p1", identifier: "main", name: "Main", role: "system", content: "hi", enabled: true }],
              regexScripts: [{ id: "rx1", name: "r1", findRegex: "/__noop_mock_1__/", replaceString: "b", enabled: true, markdownOnly: true, promptOnly: false, placement: ["ai_output"] }],
            },
            {
              id: "preset_meow",
              name: "Meowssiah-2.1.9-3",
              description: "测试预设 B",
              outputMode: "direct_narrative",
              sampling: { temperature: 1.0, topP: 0.95, maxTokens: 65535, frequencyPenalty: 0, presencePenalty: 0 },
              prompts: [{ id: "p2", identifier: "main", name: "Main", role: "system", content: "hi", enabled: true }],
              regexScripts: [{ id: "rx2", name: "r2", findRegex: "/__noop_mock_2__/", replaceString: "b", enabled: true, markdownOnly: true, promptOnly: false, placement: ["ai_output"] }],
              spresetEnabled: true,
              spreset: {
                finalRequestProcessing: { enabled: true, script: "({ request }) => request" },
                toolBindings: {
                  tool_1: { enabled: true, name: "t1", description: "d", code: "() => {}", stealth: true },
                },
                outputPreprocessing: { enabled: false, script: "", consumeToolCalls: false, toolCallFormatter: { enabled: false, script: "" } },
                chatSquash: { enabled: false, role: "user", userPrefix: "", userSuffix: "", charPrefix: "", charSuffix: "", enableStopString: false, stopString: "", enableSquashedSeparator: false, squashedSeparatorString: "" },
                forcedPostProcessing: { enabled: false, mode: "none" },
              },
            },
          ],
          worldbooks: [
            {
              id: "wb_smoke_1",
              name: "霓虹都市档案书",
              description: "用于验证世界书正文排版与独立滚动记忆",
              globalActive: false,
              entries: [
                {
                  id: "wb_entry_alpha",
                  name: "霓虹港区设定",
                  keys: ["港区", "霓虹"],
                  content: Array.from({ length: 48 }, (_, i) => `【港区条目第 ${i + 1} 段】雨幕下的全息招牌与潮湿铁桥交错延伸。`).join("\n"),
                  enabled: true,
                  constant: false,
                  position: "before_char",
                  depth: 4,
                  order: 100,
                },
                {
                  id: "wb_entry_beta",
                  name: "旧城地铁回路",
                  keys: ["地铁", "回路"],
                  content: Array.from({ length: 48 }, (_, i) => `【地铁回路第 ${i + 1} 段】废弃站台仍保留着旧世代的应急信号灯。`).join("\n"),
                  enabled: true,
                  constant: false,
                  position: "before_char",
                  depth: 4,
                  order: 101,
                },
              ],
            },
          ],
          personas: [{ id: "p_default", name: "旅人", description: "" }],
          defaultPersonaId: "p_default",
          regexScripts: [],
          modelProfiles: [],
          globalVars: {},
        };

        const syncState = {
          ok: true,
          deviceId: "dev_pc_desktop",
          config: {
            lanEnabled: true,
            lanPort: 17865,
            lanPeerUrl: "",
            lanPeerToken: "",
            webdavUrl: "https://dav.jianguoyun.com/dav/",
            webdavUsername: "elaina_user",
            webdavPasswordSet: true,
            webdavAutoSync: false,
            includeAvatars: true,
            includeApiKeys: false,
          },
          lanServer: {
            running: true,
            port: 17865,
            pairingToken: "0123456789abcdef0123456789abcdef",
            urls: ["http://192.168.1.88:17865"],
            pairingUri:
              "elaina-sync://pair?url=http%3A%2F%2F192.168.1.88%3A17865&token=0123456789abcdef0123456789abcdef",
          },
          localCounts: { cards: 2, sessions: 2, presets: 1, worldbooks: 0 },
        };

        let nextCbId = 1;
        window.__TAURI_INTERNALS__ = {
          metadata: {
            currentWindow: { label: "theater" },
            currentWebview: { label: "theater", windowLabel: "theater" },
          },
          transformCallback: () => nextCbId++,
          convertFileSrc: (filePath) => {
            const norm = String(filePath || "").replace(/\\/g, "/");
            if (norm.startsWith("/fonts/") || norm.startsWith("/mock-gallery/")) return `${base}${norm}`;
            return norm;
          },
          invoke: async (cmd, args = {}) => {
            if (cmd === "get_my_label") return "theater";
            if (cmd === "plugin:window|is_maximized") return windowMaximized;
            if (cmd === "plugin:window|toggle_maximize") {
              counters.toggleMaxCalls += 1;
              windowMaximized = !windowMaximized;
              return null;
            }
            if (cmd === "plugin:window|minimize") {
              counters.minimizeCalls += 1;
              return null;
            }
            if (cmd.startsWith("plugin:event|")) return 1;
            if (cmd !== "dispatch_app_command") return null;

            const envelope = args.command || {};
            const kind = envelope.kind;
            const payload = envelope.payload || {};
            const ok = (data) => ({
              protocol_version: "elaina.backend.v1.0",
              command_id: envelope.id || "mock_cmd",
              ok: true,
              status: "completed",
              payload: data,
              timestamp: new Date().toISOString(),
            });

            if (kind === "render_resource_read" && payload.resource === "font_path") {
              return ok("/fonts/LXGWWenKai-Regular.ttf");
            }
            if (kind === "speech_synthesize") {
              counters.ttsSynthesizeCalls += 1;
              if (payload.provider) counters.ttsProviders.push(payload.provider);
              if (typeof payload.speed === "number") counters.ttsSpeeds.push(payload.speed);
              counters.ttsCalls.push({
                text: payload.text || "",
                provider: payload.provider || "",
                model: payload.model || "",
                ref_audio_path: payload.ref_audio_path || "",
                emo_vector: Array.isArray(payload.emo_vector) ? payload.emo_vector : null,
                emo_alpha: typeof payload.emo_alpha === "number" ? payload.emo_alpha : null,
                speed: typeof payload.speed === "number" ? payload.speed : null,
              });
              if (payload.provider === "indextts25-native") {
                counters.inFlightIndexTts += 1;
                if (counters.inFlightIndexTts > counters.maxConcurrentIndexTts) {
                  counters.maxConcurrentIndexTts = counters.inFlightIndexTts;
                }
                await new Promise((r) => setTimeout(r, 45));
                counters.inFlightIndexTts = Math.max(0, counters.inFlightIndexTts - 1);
              }
              return ok({ wav_path: `${base}/mock-tts/silent.wav` });
            }
            if (kind === "settings_read") {
              if (payload.scope === "theater_tts_voices") {
                counters.ttsVoicesCalls += 1;
                return ok({
                  ok: true,
                  providerId: "kokoro-zh-native",
                  ready: true,
                  bundleDir: "/mock-kokoro",
                  error: null,
                  defaultNarratorVoice: "zf_001",
                  defaultDialogueVoice: "zf_003",
                  curatedPresets: [
                    { id: "narrator_clear", label: "清润旁白", group: "narration", expr: "zf_001" },
                    { id: "dialogue_gentle", label: "温柔少女", group: "dialogue", expr: "zf_003" },
                  ],
                  voices: ["zf_001", "zf_002", "zf_003", "zm_010", "af_maple"],
                  indexTts25: {
                    providerId: "indextts25-native",
                    ready: true,
                    bundleDir: "/mock-indextts25",
                    defaultRefAudioPath: "Characters/Elaina/Voice/Normal.wav",
                    sampleRefAudios: [
                      { label: "伊蕾娜 · Normal", path: "Characters/Elaina/Voice/Normal.wav" },
                      { label: "伊蕾娜 · Gentle", path: "Characters/Elaina/Voice/Gentle.wav" },
                    ],
                    emotionLabels: ["开心", "愤怒", "悲伤", "恐惧", "厌恶", "低落", "惊喜", "平静"],
                    emotionPresets: [
                      { id: "neutral", label: "自然原声", emoAlpha: 0.0, emoVector: [0, 0, 0, 0, 0, 0, 0, 0] },
                      { id: "gentle", label: "温柔轻语", emoAlpha: 0.65, emoVector: [0.15, 0, 0, 0, 0, 0.1, 0, 0.65] },
                      { id: "teasing", label: "俏皮挑逗", emoAlpha: 0.7, emoVector: [0.55, 0, 0, 0, 0, 0, 0.25, 0] },
                      { id: "shy_flustered", label: "羞怯微颤", emoAlpha: 0.7, emoVector: [0.15, 0, 0, 0.25, 0, 0, 0.45, 0] },
                      { id: "melancholy", label: "低落委屈", emoAlpha: 0.7, emoVector: [0, 0, 0.45, 0, 0, 0.5, 0, 0] },
                      { id: "intense", label: "冷厉压迫", emoAlpha: 0.7, emoVector: [0, 0.65, 0, 0, 0.2, 0, 0, 0] },
                    ],
                  },
                });
              }
              if (payload.scope === "runtime_config") {
                return ok({
                  reason_primary: { provider: "openai", model: "claude-sonnet-4" },
                  providers: {},
                });
              }
              if (payload.scope === "model_catalog") {
                return ok({ version: 1, providers: {} });
              }
              if (payload.scope === "theater_state") {
                if (payload.slim) {
                  counters.slimStateCalls += 1;
                  const activeCid = payload.activeCardId || payload.active_card_id || "card_rose";
                  return ok({
                    ...stateSnapshot,
                    cards: stateSnapshot.cards.map((c) => (c.id === activeCid ? c : toSlimCard(c))),
                  });
                }
                return ok(stateSnapshot);
              }
              if (payload.scope === "theater_card") {
                counters.getCardCalls += 1;
                const cid = payload.cardId || payload.card_id || "";
                return ok({ ok: true, card: fullCardsById[cid] || fullCardsById.card_rose });
              }
              if (payload.scope === "theater_session") {
                const sid = payload.session_id || payload.sessionId || "sess_rose";
                return ok(sessionsById[sid] || sessRose);
              }
              if (payload.scope === "theater_card_gallery_files") {
                const cid = payload.card_id || payload.cardId || "card_rose";
                return ok({
                  cardId: cid,
                  defaultDir: "/mock-gallery",
                  effectiveDir: "/mock-gallery",
                  exists: true,
                  files:
                    cid === "card_rose"
                      ? [
                          {
                            fileName: "cg_smile.png",
                            relativePath: "cg_smile.png",
                            fullPath: "/mock-gallery/cg_smile.png",
                            sizeBytes: 68,
                          },
                        ]
                      : [],
                });
              }
              if (payload.scope === "theater_sync_status") {
                return ok(syncState);
              }
              return ok({});
            }
            if (payload.action === "theater_sync_config") {
              syncState.config = {
                ...syncState.config,
                ...(payload.lanEnabled !== undefined ? { lanEnabled: Boolean(payload.lanEnabled) } : {}),
                ...(payload.lanPort !== undefined ? { lanPort: Number(payload.lanPort) } : {}),
                ...(payload.lanPeerUrl !== undefined ? { lanPeerUrl: String(payload.lanPeerUrl) } : {}),
                ...(payload.lanPeerToken !== undefined ? { lanPeerToken: String(payload.lanPeerToken) } : {}),
                ...(payload.webdavUrl !== undefined ? { webdavUrl: String(payload.webdavUrl) } : {}),
                ...(payload.webdavUsername !== undefined ? { webdavUsername: String(payload.webdavUsername) } : {}),
                ...(payload.webdavPassword ? { webdavPasswordSet: true } : {}),
                ...(payload.webdavAutoSync !== undefined ? { webdavAutoSync: Boolean(payload.webdavAutoSync) } : {}),
                ...(payload.includeAvatars !== undefined ? { includeAvatars: Boolean(payload.includeAvatars) } : {}),
                ...(payload.includeApiKeys !== undefined ? { includeApiKeys: Boolean(payload.includeApiKeys) } : {}),
              };
              if (payload.rotateToken || payload.rotate_token) {
                const nextToken = "fedcba9876543210fedcba9876543210";
                syncState.lanServer = {
                  ...syncState.lanServer,
                  pairingToken: nextToken,
                  pairingUri: `elaina-sync://pair?url=${encodeURIComponent(syncState.lanServer.urls[0])}&token=${nextToken}`,
                };
              }
              syncState.lanServer = {
                ...syncState.lanServer,
                running: Boolean(syncState.config.lanEnabled),
                port: syncState.config.lanPort,
              };
              return ok(JSON.parse(JSON.stringify(syncState)));
            }
            if (payload.action === "theater_sync_now") {
              const target = payload.target === "webdav" ? "webdav" : "lan";
              return ok({
                ok: true,
                target,
                pulledCards: 2,
                pushedCards: 1,
                pulledAvatars: 2,
                mergedSessions: 3,
                preservedBranches: 1,
                syncedConfigBundle: true,
                syncedAt: new Date().toISOString(),
                message:
                  target === "lan"
                    ? "局域网双向合并完成：故事树双端分支已完整保留"
                    : "WebDAV 云端增量同步完成：故事树双端分支已完整保留",
              });
            }
            if (payload.action === "theater_audio_lease") {
              return ok({ token: 42 });
            }
            if (payload.action === "theater_update_persona_analyzer") {
              const sid = payload.sessionId || payload.session_id || "sess_rose";
              const sess = sessionsById[sid] || sessRose;
              if (payload.importRubyJson || payload.import_ruby_json) {
                const parsed = JSON.parse(String(payload.importRubyJson || payload.import_ruby_json));
                const tasks = Array.isArray(parsed.tasks) ? parsed.tasks : [];
                sess.personaAnalyzerEnabled = true;
                sess.personaAnalyzerConfig = {
                  enabledByDefault: true,
                  cycleLength: Number(parsed.cycleLength) || 4,
                  useKvSafeDepth: true,
                  kvSafeDepth: 2,
                  sanitizeCliches: true,
                  sourceLabel: "RUBY",
                  formatProtection: { beforeTags: [], afterTags: [] },
                  tasks: tasks.map((t, i) => ({
                    id: t.id || `ruby_t_${i}`,
                    enabled: t.enabled !== false,
                    displayName: t.displayName || t.outputKey || `任务 ${i + 1}`,
                    cyclePositions: Array.isArray(t.cyclePositions) ? t.cyclePositions : [3],
                    promptKey: t.promptKey || "",
                    promptTemplate: t.promptTemplate || "",
                    outputKey: t.outputKey || "动态人设档案",
                    extraKeys: Array.isArray(t.extraKeys) ? t.extraKeys : [],
                    outputVarName: t.outputVarName || "",
                    outputConstant: t.outputConstant !== false,
                    position: 4,
                    depth: 2,
                    order: 78,
                    manualOnly: Boolean(t.manualOnly),
                    readChatVars: false,
                    readTagMode: "",
                    readTags: [],
                  })),
                };
              } else {
                if (typeof payload.enabled === "boolean") {
                  sess.personaAnalyzerEnabled = payload.enabled;
                }
                const templateId = payload.templateId || payload.template_id;
                if (templateId) {
                  const isDeep = templateId === "living_mind_deep";
                  const isLite = templateId === "living_mind_lite";
                  sess.personaAnalyzerConfig = {
                    enabledByDefault: false,
                    cycleLength: isDeep || isLite ? 2 : 4,
                    useKvSafeDepth: true,
                    kvSafeDepth: 2,
                    sanitizeCliches: true,
                    templateId,
                    sourceLabel: isDeep
                      ? "living-mind-deep"
                      : isLite
                        ? "living-mind-lite"
                        : "built-in",
                    formatProtection: { beforeTags: [], afterTags: [] },
                    tasks: isDeep
                      ? [
                          {
                            id: "mind_epistemic",
                            enabled: true,
                            displayName: "认知与误判账本",
                            cyclePositions: [2],
                            promptKey: "",
                            promptTemplate: "",
                            outputKey: "意识·认知账本",
                            extraKeys: [],
                            outputVarName: "",
                            outputConstant: true,
                            position: 4,
                            depth: 2,
                            order: 78,
                            manualOnly: false,
                            readChatVars: true,
                            readTagMode: "",
                            readTags: [],
                          },
                          {
                            id: "mind_subtext",
                            enabled: true,
                            displayName: "内在摩擦与潜台词",
                            cyclePositions: [2],
                            promptKey: "",
                            promptTemplate: "",
                            outputKey: "意识·潜台词",
                            extraKeys: [],
                            outputVarName: "",
                            outputConstant: true,
                            position: 4,
                            depth: 2,
                            order: 79,
                            manualOnly: false,
                            readChatVars: true,
                            readTagMode: "",
                            readTags: [],
                          },
                          {
                            id: "mind_agency",
                            enabled: true,
                            displayName: "主体性与动机审计",
                            cyclePositions: [2],
                            promptKey: "",
                            promptTemplate: "",
                            outputKey: "意识·主体动机",
                            extraKeys: [],
                            outputVarName: "",
                            outputConstant: true,
                            position: 4,
                            depth: 2,
                            order: 80,
                            manualOnly: false,
                            readChatVars: true,
                            readTagMode: "",
                            readTags: [],
                          },
                        ]
                      : [
                          {
                            id: isLite ? "mind_lite_boundary" : "default_arc",
                            enabled: true,
                            displayName: isLite ? "知情边界与主体议程" : "角色心理与关系演进",
                            cyclePositions: [isLite ? 2 : 3],
                            promptKey: "",
                            promptTemplate: "",
                            outputKey: isLite ? "意识·日常松弛" : "动态人设档案",
                            extraKeys: [],
                            outputVarName: "",
                            outputConstant: true,
                            position: 4,
                            depth: 2,
                            order: 78,
                            manualOnly: false,
                            readChatVars: false,
                            readTagMode: "",
                            readTags: [],
                          },
                        ],
                  };
                }
                if (payload.initDefault || payload.init_default) {
                  sess.personaAnalyzerConfig = {
                    enabledByDefault: false,
                    cycleLength: 4,
                    useKvSafeDepth: true,
                    kvSafeDepth: 2,
                    sanitizeCliches: true,
                    sourceLabel: "built-in",
                    formatProtection: { beforeTags: [], afterTags: [] },
                    tasks: [
                      {
                        id: "default_arc",
                        enabled: true,
                        displayName: "角色心理与关系演进",
                        cyclePositions: [3],
                        promptKey: "",
                        promptTemplate: "",
                        outputKey: "动态人设档案",
                        extraKeys: [],
                        outputVarName: "",
                        outputConstant: true,
                        position: 4,
                        depth: 2,
                        order: 78,
                        manualOnly: false,
                        readChatVars: false,
                        readTagMode: "",
                        readTags: [],
                      },
                    ],
                  };
                }
                if (payload.config) {
                  sess.personaAnalyzerConfig = payload.config;
                }
              }
              return ok({ ok: true, session: JSON.parse(JSON.stringify(sess)) });
            }
            if (payload.action === "theater_run_persona_analyzer") {
              const sid = payload.sessionId || payload.session_id || "sess_rose";
              const sess = sessionsById[sid] || sessRose;
              const leafId = sess.activeLeafId || "__root__";
              const entries = [
                {
                  id: "entry_active_1",
                  taskId: sess.personaAnalyzerConfig?.tasks?.[0]?.id || "t_ruby",
                  outputKey: "角色心境",
                  title: "蔷薇少女 · 当前心境",
                  content: "她表面保持礼貌距离，实则已经开始在意你的脚步声与停顿。",
                  extraKeys: ["信任", "月夜"],
                  group: "active",
                  enabled: true,
                  constant: true,
                  depthOverride: null,
                  order: 78,
                  updatedAt: Date.now(),
                  sourceNodeId: leafId,
                  sanitizedHits: 1,
                },
                {
                  id: "entry_pinned_1",
                  taskId: "t_pin",
                  outputKey: "长期誓约",
                  title: "庄园约定",
                  content: "曾许诺在雨停前回到玫瑰花房。",
                  extraKeys: ["花房"],
                  group: "pinned",
                  enabled: true,
                  constant: true,
                  depthOverride: null,
                  order: 79,
                  updatedAt: Date.now(),
                  sourceNodeId: leafId,
                  sanitizedHits: 0,
                },
              ];
              sess.branchPersonaDossiers = {
                ...(sess.branchPersonaDossiers || {}),
                [leafId]: {
                  entries,
                  taskBookmarks: { [entries[0].taskId]: leafId },
                  lastRunAt: Date.now(),
                  lastError: null,
                },
              };
              return ok({
                ok: true,
                session: JSON.parse(JSON.stringify(sess)),
                ranCount: 1,
                updatedEntries: entries,
              });
            }
            if (payload.action === "theater_update_persona_dossier_entry") {
              const sid = payload.sessionId || payload.session_id || "sess_rose";
              const sess = sessionsById[sid] || sessRose;
              const leafId = sess.activeLeafId || "__root__";
              const state = sess.branchPersonaDossiers?.[leafId];
              if (state) {
                const eid = payload.entryId || payload.entry_id;
                if (payload.delete) {
                  state.entries = state.entries.filter((e) => e.id !== eid);
                } else {
                  state.entries = state.entries.map((e) =>
                    e.id === eid
                      ? {
                          ...e,
                          ...(payload.title !== undefined ? { title: payload.title } : {}),
                          ...(payload.content !== undefined ? { content: payload.content } : {}),
                          ...(payload.group !== undefined ? { group: payload.group } : {}),
                          ...(payload.enabled !== undefined ? { enabled: payload.enabled } : {}),
                          ...(payload.constant !== undefined ? { constant: payload.constant } : {}),
                          ...(payload.extraKeys !== undefined ? { extraKeys: payload.extraKeys } : {}),
                        }
                      : e,
                  );
                }
              }
              return ok({ ok: true, session: JSON.parse(JSON.stringify(sess)) });
            }
            if (payload.action === "theater_generate_sparks") {
              counters.sparksCalls += 1;
              const hint = payload.style_hint || payload.styleHint || "综合";
              return ok({
                sparks: [`[${hint}] 主动握住她的手`, `[${hint}] 轻笑一声回应`],
                modelUsed: "claude-haiku-4-5",
                session: sessRose,
              });
            }
            if (payload.action === "theater_send_turn") {
              counters.sendCalls += 1;
              return await new Promise((resolveSend) => {
                const timer = setTimeout(() => {
                  pendingSendResolver = null;
                  resolveSend(ok({ session: sessRose }));
                }, 4000);
                pendingSendResolver = () => {
                  clearTimeout(timer);
                  resolveSend(ok({ session: sessRose }));
                };
              });
            }
            if (payload.action === "theater_cancel_turn") {
              counters.cancelCalls += 1;
              if (pendingSendResolver) {
                const fn = pendingSendResolver;
                pendingSendResolver = null;
                fn();
              }
              return ok({ cancelled: true });
            }
            return ok({});
          },
        };
      },
      { base: baseUrl },
    );

    await appPage.goto(`${baseUrl}/index.html?window=theater`, { waitUntil: "domcontentloaded" });
    await appPage.waitForSelector(".theater-stage-root", { timeout: 10000 });
    await appPage.waitForSelector(".tavern-prose-flow .theater-manuscript-para", { timeout: 10000 });

    // L1. Verify App.tsx WOFF2 font loading (LXGW WenKai 400 & 500 + Cinzel Decorative 700, 0 .ttf)
    await appPage.waitForFunction(
      () => {
        const list = Array.from(document.fonts);
        const has = (fam, w) =>
          list.some((f) => f.family.replace(/^["']|["']$/g, "") === fam && String(f.weight) === w && f.status === "loaded");
        return (
          has("LXGW WenKai", "400") &&
          has("LXGW WenKai", "500") &&
          has("Cinzel Decorative", "700")
        );
      },
      null,
      { timeout: 10000 },
    );
    assert.deepEqual(
      ttfFallbackRequests,
      [],
      `App.tsx WOFF2 loading must trigger 0 .ttf requests, got: ${ttfFallbackRequests.join(", ")}`,
    );
    for (const expectedAppWoff2 of [
      "LXGWWenKai-Regular.woff2",
      "LXGWWenKai-Medium.woff2",
      "CinzelDecorative-Bold.woff2",
    ]) {
      assert.ok(
        fontRequests.includes(expectedAppWoff2),
        `Expected App.tsx to request ${expectedAppWoff2} on /fonts/*, got: ${fontRequests.join(", ")}`,
      );
    }

    // L2. Verify Adaptive Chameleon Light Rose palette + collapsed paragraph flow + full-width prose (no 42em squeeze)
    const lightStageState = await appPage.evaluate(() => {
      const root = document.querySelector(".theater-stage-root");
      const proseCol = document.querySelector(".tavern-prose-column");
      const proseColStyle = proseCol ? getComputedStyle(proseCol) : null;
      const proseWidth = proseCol ? proseCol.getBoundingClientRect().width : 0;
      const paras = document.querySelectorAll(".tavern-prose-flow .theater-manuscript-para");
      const dialogueSpan = Array.from(document.querySelectorAll(".tavern-prose-flow span")).find((el) =>
        (el.textContent || "").includes("我们走吧"),
      );
      const dialogueColor = dialogueSpan ? dialogueSpan.style.color : "";
      const shadowDetailsSummary = Array.from(document.querySelectorAll("*"))
        .map((el) => el.shadowRoot?.querySelector("details summary")?.textContent?.trim() || "")
        .find(Boolean) || "";
      const hasQuill = Boolean(document.querySelector(".theater-floating-quill"));
      const hasWaxSeal = Boolean(document.querySelector(".theater-wax-seal"));
      return {
        stageTheme: root?.getAttribute("data-stage-theme"),
        pipeline: root?.getAttribute("data-render-pipeline"),
        adaptiveDark: root?.getAttribute("data-adaptive-dark"),
        modernChrome: root?.getAttribute("data-modern-chrome"),
        accent: root?.style.getPropertyValue("--card-accent").trim(),
        accentInk: root?.style.getPropertyValue("--card-accent-ink").trim(),
        paraCount: paras.length,
        dialogueColor,
        shadowDetailsSummary,
        proseMaxWidth: proseColStyle?.maxWidth || "",
        proseWidth,
        hasQuill,
        hasWaxSeal,
      };
    });
    assert.equal(lightStageState.stageTheme, "adaptive");
    assert.equal(lightStageState.pipeline, "tavern_compat");
    assert.equal(lightStageState.adaptiveDark, "0");
    assert.equal(lightStageState.modernChrome, "1");
    assert.ok(
      lightStageState.accent && lightStageState.accent !== "#4B5563",
      `Expected chromatic rose --card-accent, got: ${JSON.stringify(lightStageState)}`,
    );
    assert.ok(lightStageState.accentInk, "Expected --card-accent-ink set on adaptive light stage");
    assert.equal(
      lightStageState.paraCount,
      2,
      "Collapsed blank-line prose before <details> must still render as 2 separate <p> blocks inside .tavern-prose-flow",
    );
    assert.ok(
      Boolean(lightStageState.dialogueColor),
      `Dialogue span 「我们走吧。」 must preserve TheaterStaticRichText coloring even when followed by <details>, got: ${JSON.stringify(lightStageState)}`,
    );
    assert.equal(
      lightStageState.shadowDetailsSummary,
      "状态栏",
      "Trailing <details> status bar must render cleanly inside Shadow DOM alongside rich prose",
    );

    // L2b. Verify bare Markdown `![微笑立绘](cg_smile.png)` resolves via local gallery & opens Lightbox on click
    const localGalleryImg = appPage.locator('.tavern-prose-flow img[alt="微笑立绘"]');
    await localGalleryImg.waitFor({ state: "visible", timeout: 5000 });
    await appPage.waitForFunction(
      () => {
        const img = document.querySelector('.tavern-prose-flow img[alt="微笑立绘"]');
        return Boolean(img && img.getAttribute("src")?.includes("/mock-gallery/cg_smile.png") && img.complete && img.naturalWidth > 0);
      },
      null,
      { timeout: 5000 },
    );
    await localGalleryImg.click();
    const lightboxDialog = appPage.locator('[role="dialog"][aria-label*="全屏赏阅"]');
    await lightboxDialog.waitFor({ state: "visible", timeout: 5000 });
    await appPage.keyboard.press("Escape");
    await lightboxDialog.waitFor({ state: "hidden", timeout: 3000 });
    assert.equal(
      lightStageState.proseMaxWidth,
      "none",
      `Prose column must not be constrained to narrow 42em, got maxWidth=${lightStageState.proseMaxWidth}`,
    );
    assert.ok(
      lightStageState.proseWidth > 800,
      `Prose column must fill the 1280px reading stage comfortably without 42em blank walls, got ${lightStageState.proseWidth}px`,
    );
    assert.equal(lightStageState.hasQuill, false, "Modern tavern_compat stage must not mount floating quill SVG");
    assert.equal(lightStageState.hasWaxSeal, false, "Modern tavern_compat stage must not mount wax seal button");

    // L3. Flat top bar (`目录`, `意识`, `记忆`, `图库`, `藏书阁`, `工坊`, `分支树`), Minimize/Maximize controls,
    // and unified non-parchment adaptive theming on `目录` drawer, `剧场设定` popover, and `藏书阁`
    assert.equal(
      await appPage.locator('button[aria-haspopup="menu"]').count(),
      0,
      "Top bar must be flat with no folded 「更多」 dropdown menu",
    );
    const headerText = await appPage.locator("header").innerText();
    for (const label of ["预设", "目录", "意识", "记忆", "图库", "藏书阁", "工坊", "分支树", "(2)"]) {
      assert.ok(headerText.includes(label), `Flat top bar must directly expose ${label}, got: ${headerText}`);
    }
    const minBtn = appPage.locator('button[aria-label="最小化妮可冒险谭"]');
    const maxBtn = appPage.locator('button[aria-label="最大化妮可冒险谭窗口"]');
    await minBtn.waitFor({ state: "visible", timeout: 5000 });
    await maxBtn.waitFor({ state: "visible", timeout: 5000 });
    await minBtn.click();
    const radiusBeforeMax = await appPage.evaluate(() => {
      const root = document.querySelector(".theater-stage-root");
      return {
        maximized: root?.getAttribute("data-window-maximized"),
        borderRadius: root ? getComputedStyle(root).borderRadius : "",
      };
    });
    assert.equal(radiusBeforeMax.maximized, "0");
    assert.ok(
      radiusBeforeMax.borderRadius && radiusBeforeMax.borderRadius !== "0px",
      `Unmaximized Theater window must keep rounded corners, got: ${JSON.stringify(radiusBeforeMax)}`,
    );
    await maxBtn.click();
    await appPage.locator('button[aria-label="还原妮可冒险谭窗口"]').waitFor({ state: "visible", timeout: 5000 });
    const radiusWhileMax = await appPage.evaluate(() => {
      const root = document.querySelector(".theater-stage-root");
      return {
        maximized: root?.getAttribute("data-window-maximized"),
        borderRadius: root ? getComputedStyle(root).borderRadius : "",
      };
    });
    assert.equal(radiusWhileMax.maximized, "1");
    assert.equal(
      radiusWhileMax.borderRadius,
      "0px",
      `Maximized Theater window must drop borderRadius to 0px (no 4-corner cutouts), got: ${JSON.stringify(radiusWhileMax)}`,
    );
    await appPage.locator('button[aria-label="还原妮可冒险谭窗口"]').click();
    await maxBtn.waitFor({ state: "visible", timeout: 5000 });
    const radiusAfterRestore = await appPage.evaluate(() => {
      const root = document.querySelector(".theater-stage-root");
      return root ? getComputedStyle(root).borderRadius : "";
    });
    assert.ok(
      radiusAfterRestore && radiusAfterRestore !== "0px",
      `Restored Theater window must restore rounded corners, got: ${radiusAfterRestore}`,
    );
    const winCtlCounters = await appPage.evaluate(() => window.__theaterSmokeCounters);
    assert.equal(winCtlCounters.minimizeCalls, 1, "Minimize button must invoke plugin:window|minimize");
    assert.equal(winCtlCounters.toggleMaxCalls, 2, "Maximize/Restore button must invoke plugin:window|toggle_maximize");

    // L3b. Verify adaptive light porcelain theming (zero yellow parchment #F6EFE2/#F8F0E0) on 目录, 剧场设定, 藏书阁
    // and verify slim catalog metadata (`世界书 7`, `前端兼容`) renders BEFORE any on-demand `theater_card` hydration.
    await appPage.locator('header button:has-text("目录")').click();
    const catalogAside = appPage.locator("aside.theater-subpanel").first();
    await catalogAside.waitFor({ state: "visible", timeout: 5000 });
    const catalogBg = await catalogAside.evaluate((el) => getComputedStyle(el).backgroundColor);
    assert.equal(
      catalogBg,
      "rgb(255, 255, 255)",
      `目录 drawer must use neutral porcelain white on adaptive light stage, got: ${catalogBg}`,
    );
    const catalogText = await catalogAside.innerText();
    assert.ok(
      catalogText.includes("世界书 7"),
      `Slim summary card in 目录 must display lorebookCount ('世界书 7') before hydration, got: ${catalogText}`,
    );
    const slimCountersBeforeSwitch = await appPage.evaluate(() => window.__theaterSmokeCounters);
    assert.ok(
      slimCountersBeforeSwitch.slimStateCalls >= 1,
      `Initial theater_state load must request slim=true, got: ${JSON.stringify(slimCountersBeforeSwitch)}`,
    );
    assert.equal(
      slimCountersBeforeSwitch.getCardCalls,
      0,
      `Inactive slim card must NOT call theater_card until selected/expanded, got: ${JSON.stringify(slimCountersBeforeSwitch)}`,
    );
    // Verify full-width split bookshelf layout (physical shelf plank + right reading desk + view toggle)
    assert.ok(
      (await catalogAside.locator('[data-testid="bookshelf-plank"]').count()) >= 1 &&
        (await catalogAside.locator('[data-testid="bookshelf-desk"]').isVisible()),
      "Bookshelf catalog must render physical shelf plank and right reading desk",
    );
    await catalogAside.locator('button:has-text("列表")').click();
    assert.equal(
      await catalogAside.locator('[data-testid="bookshelf-plank"]').count(),
      0,
      "Switching catalog to 列表 view must switch out of shelf planks",
    );
    await catalogAside.locator('button:has-text("书架")').click();
    await catalogAside.locator('button:has-text("收起")').click();

    await appPage.locator('button[aria-label="打开剧场设定"]').click();
    const settingsPopover = appPage.locator(".grimoire-sheet.theater-subpanel").first();
    await settingsPopover.waitFor({ state: "visible", timeout: 5000 });
    const settingsBg = await settingsPopover.evaluate((el) => getComputedStyle(el).backgroundColor);
    assert.equal(
      settingsBg,
      "rgb(255, 255, 255)",
      `剧场设定 popover must use neutral porcelain white on adaptive light stage, got: ${settingsBg}`,
    );
    await appPage.locator('button[aria-label="打开剧场设定"]').click();

    await appPage.locator('header button:has-text("藏书阁")').click();
    const codexPanel = appPage.locator(".theater-codex-surface").first();
    await codexPanel.waitFor({ state: "visible", timeout: 5000 });
    const codexBg = await codexPanel.evaluate((el) => getComputedStyle(el).backgroundColor);
    assert.equal(
      codexBg,
      "rgb(255, 255, 255)",
      `藏书阁 panel must use neutral porcelain white on adaptive light stage, got: ${codexBg}`,
    );
    await appPage.locator('header button:has-text("藏书阁")').click();

    // L3b-2 (#174): Centralized sub-panel mutual exclusion:
    // Clicking 藏书阁 -> 目录 -> 分支树 -> 调优台 must close the previous panel and surface the new one on top.
    await appPage.locator('header button:has-text("藏书阁")').click();
    await codexPanel.waitFor({ state: "visible", timeout: 5000 });
    await appPage.locator('header button:has-text("目录")').click();
    await catalogAside.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      await codexPanel.count(),
      0,
      "Clicking 目录 while 藏书阁 is open must mutually close 藏书阁",
    );
    await appPage.locator('header button:has-text("分支树")').click();
    const branchTreeHeading = appPage.locator('h2:has-text("篇章分支树")');
    await branchTreeHeading.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      await catalogAside.locator('h2:has-text("角色书架")').count(),
      0,
      "Clicking 分支树 while 目录 is open must mutually close 目录",
    );
    await appPage.locator('header button[aria-label="预设"]').click();
    const presetTuningDialog = appPage.locator('[role="dialog"][aria-label*="当前预设"]');
    await presetTuningDialog.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      await branchTreeHeading.count(),
      0,
      "Clicking 预设 while 分支树 is open must mutually close 分支树",
    );
    await appPage.keyboard.press("Escape");
    await presetTuningDialog.waitFor({ state: "hidden", timeout: 5000 });

    // L3c (#166): Theater Narrative Reader Engine (Light adaptive surface) — zero mount TTS calls,
    // click Chapter Bar `朗读` -> mounts TheaterReaderBar, highlights data-reader-para="0",
    // lookahead-2 prefetches via kokoro-zh-native, toggles 全文/仅对白, opens 声线 popover, closes cleanly.
    const ttsBeforeRead = await appPage.evaluate(() => window.__theaterSmokeCounters.ttsVoicesCalls);
    assert.equal(ttsBeforeRead, 0, "theater_tts_voices must NOT be fetched before user activates Reader");
    const chapterReadBtn = appPage.locator('button:has-text("朗读")').first();
    await chapterReadBtn.waitFor({ state: "visible", timeout: 5000 });
    await chapterReadBtn.click();
    const readerBar = appPage.locator('[data-testid="theater-reader-bar"]');
    await readerBar.waitFor({ state: "visible", timeout: 5000 });
    await appPage.locator('[data-reader-para="0"].theater-reader-para-active').waitFor({
      state: "visible",
      timeout: 5000,
    });
    const readerStartCounters = await appPage.evaluate(() => window.__theaterSmokeCounters);
    assert.ok(
      readerStartCounters.ttsSynthesizeCalls >= 2,
      `Dual-track lookahead must synthesize narration + dialogue segments on start, got: ${JSON.stringify(readerStartCounters)}`,
    );
    const narrationCall = readerStartCounters.ttsCalls.find((c) => c.text.includes("夜风拂过"));
    const dialogueCall = readerStartCounters.ttsCalls.find((c) => c.text.includes("我们走吧"));
    assert.equal(
      narrationCall?.provider,
      "kokoro-zh-native",
      `Dual mode must route narration to kokoro-zh-native, got: ${JSON.stringify(narrationCall)}`,
    );
    assert.equal(
      dialogueCall?.provider,
      "indextts25-native",
      `Dual mode must route dialogue to indextts25-native when ready, got: ${JSON.stringify(dialogueCall)}`,
    );
    assert.equal(
      dialogueCall?.ref_audio_path,
      "Characters/Elaina/Voice/Normal.wav",
      `IndexTTS-2.5 dialogue must pass defaultRefAudioPath, got: ${JSON.stringify(dialogueCall)}`,
    );
    assert.equal(
      dialogueCall?.emo_alpha,
      0.65,
      `IndexTTS-2.5 dialogue must pass default emo_alpha=0.65, got: ${JSON.stringify(dialogueCall)}`,
    );
    assert.equal(
      dialogueCall?.emo_vector?.length,
      8,
      `IndexTTS-2.5 dialogue must pass 8-dim emo_vector, got: ${JSON.stringify(dialogueCall)}`,
    );
    await readerBar.locator('button:has-text("仅对白")').click();
    await appPage.waitForFunction(
      () => document.querySelector('[data-testid="reader-progress"]')?.textContent?.trim() === "1 / 1",
      null,
      { timeout: 5000 },
    );
    await readerBar.locator('button:has-text("全文")').click();
    const speedBtn = readerBar.locator('[data-testid="reader-speed-btn"]');
    const speedMetrics = await speedBtn.evaluate((el) => ({
      text: (el.textContent || "").trim(),
      scrollWidth: el.scrollWidth,
      clientWidth: el.clientWidth,
    }));
    assert.equal(
      speedMetrics.text,
      "1.0×",
      `Reader speed pill must render full '1.0×' (never '1.×'), got: ${JSON.stringify(speedMetrics)}`,
    );
    assert.ok(
      speedMetrics.scrollWidth <= speedMetrics.clientWidth + 1,
      `Reader speed pill must not clip text, got: ${JSON.stringify(speedMetrics)}`,
    );
    await readerBar.locator('button[aria-label="声线设置"]').click();
    const voicePopover = appPage.locator('[data-testid="reader-voice-popover"]');
    await voicePopover.waitFor({ state: "visible", timeout: 5000 });
    const voicePopoverText = await voicePopover.innerText();
    assert.ok(
      voicePopoverText.includes("旁白声线") &&
        voicePopoverText.includes("对白克隆与情感") &&
        voicePopoverText.includes("双轨（旁白快/对白情）") &&
        voicePopoverText.includes("俏皮挑逗"),
      `Voice popover must display dual-track engine selector, Kokoro narration & IndexTTS-2.5 presets, got: ${voicePopoverText}`,
    );
    const voiceSelectTrigger = voicePopover.locator('button[role="combobox"][aria-label="选择全部旁白声线"]');
    await voiceSelectTrigger.waitFor({ state: "visible", timeout: 5000 });
    const popoverOverflow = await voicePopover.evaluate((el) => el.scrollWidth - el.clientWidth);
    assert.ok(
      popoverOverflow <= 2,
      `Voice popover must not horizontally clip content, got overflow=${popoverOverflow}`,
    );
    await voiceSelectTrigger.click();
    const voiceSelectPortal = appPage.locator('[data-elaina-select-content="1"]').last();
    await voiceSelectPortal.waitFor({ state: "visible", timeout: 5000 });
    const voiceSelectSummary = await voiceSelectPortal.evaluate((el) => ({
      tone: el.getAttribute("data-tone"),
      text: el.textContent || "",
      options: Array.from(el.querySelectorAll('[role="option"]')).map((o) => (o.textContent || "").trim()),
    }));
    for (const grp of ["中文女声", "中文男声", "英文声线"]) {
      assert.ok(
        voiceSelectSummary.text.includes(grp),
        `Voice Radix Select portal must group into localized section '${grp}', got: ${JSON.stringify(voiceSelectSummary)}`,
      );
    }
    assert.ok(
      voiceSelectSummary.options.some((t) => t.includes("中文女声 #001 (zf_001)")) &&
        voiceSelectSummary.options.some((t) => t.includes("中文男声 #010 (zm_010)")),
      `Voice Radix Select must show localized voice labels, got: ${JSON.stringify(voiceSelectSummary)}`,
    );
    await appPage.keyboard.press("Escape");
    await voiceSelectPortal.waitFor({ state: "hidden", timeout: 3000 });
    assert.equal(
      await voicePopover.isVisible(),
      true,
      "Closing portaled Radix Select with Escape must NOT dismiss the parent voice popover",
    );
    // Select emotion preset `俏皮挑逗`, expand 8-dim emotion sliders, adjust `惊喜` -> 0.85, click IndexTTS preview
    await voicePopover.locator('button:has-text("俏皮挑逗")').click();
    await voicePopover.locator('button:has-text("精细 8 维情感调节")').click();
    const emoSliders = voicePopover.locator('[data-testid="reader-emo-sliders"]');
    await emoSliders.waitFor({ state: "visible", timeout: 5000 });
    const surpriseSlider = emoSliders.locator('input[aria-label="情感维度 惊喜"]');
    await surpriseSlider.fill("0.85");
    const callsBeforePreview = await appPage.evaluate(() => window.__theaterSmokeCounters.ttsCalls.length);
    await voicePopover.locator('[data-testid="reader-indextts-preview-btn"]').click();
    await appPage.waitForFunction(
      (prevLen) => window.__theaterSmokeCounters.ttsCalls.length > prevLen,
      callsBeforePreview,
      { timeout: 5000 },
    );
    const latestPreviewCall = await appPage.evaluate(() => {
      const list = window.__theaterSmokeCounters.ttsCalls;
      return list[list.length - 1];
    });
    assert.equal(
      latestPreviewCall?.provider,
      "indextts25-native",
      `IndexTTS preview must dispatch indextts25-native, got: ${JSON.stringify(latestPreviewCall)}`,
    );
    assert.equal(
      latestPreviewCall?.emo_alpha,
      0.7,
      `Preset 俏皮挑逗 must set emo_alpha=0.7, got: ${JSON.stringify(latestPreviewCall)}`,
    );
    assert.deepEqual(
      latestPreviewCall?.emo_vector,
      [0.55, 0, 0, 0, 0, 0, 0.85, 0],
      `Adjusting 惊喜 slider to 0.85 after 俏皮挑逗 must dispatch updated 8-dim emo_vector, got: ${JSON.stringify(latestPreviewCall)}`,
    );
    await readerBar.locator('button[aria-label="关闭朗读栏"]').click();
    await readerBar.waitFor({ state: "hidden", timeout: 5000 });

    // L3d (#206 + Bundle C): Standalone Consciousness Engine (`意识`) drawer in light adaptive mode —
    // 3-mode switcher (`日常松弛`/`深度博弈`), RUBY JSON import, manual run, group filter (`固定`), inline edit,
    // and bottom `设定` popover quick `意识引擎` switch.
    await appPage.locator('header button:has-text("意识")').click();
    const consciousnessDrawer = appPage.locator('[data-testid="consciousness-drawer"]');
    await consciousnessDrawer.waitFor({ state: "visible", timeout: 5000 });
    const analyzerPanel = consciousnessDrawer.locator('[data-testid="persona-analyzer-panel"]');
    await analyzerPanel.waitFor({ state: "visible", timeout: 5000 });
    const modeSwitcher = analyzerPanel.locator('[data-testid="consciousness-mode-switcher"]');
    await modeSwitcher.waitFor({ state: "visible", timeout: 5000 });
    await modeSwitcher.locator('button:has-text("深度博弈")').click();
    await analyzerPanel.locator('button:has-text("高级 & RUBY")').click();
    await analyzerPanel.locator('[data-testid="persona-analyzer-settings"]').waitFor({ state: "visible", timeout: 5000 });
    await analyzerPanel.locator('button:has-text("粘贴 RUBY JSON")').click();
    await analyzerPanel.locator('textarea[aria-label="粘贴 RUBY JSON 模板"]').fill(
      JSON.stringify({
        cycleLength: 5,
        tasks: [{ id: "t_ruby", displayName: "心理侧写", cyclePositions: [2, 4], outputKey: "角色心境" }],
      }),
    );
    await analyzerPanel.locator('button:has-text("确认导入")').click();
    await analyzerPanel.locator('text="RUBY 模板"').waitFor({ state: "visible", timeout: 5000 });
    await analyzerPanel.locator('button:has-text("立刻推演")').first().click();
    const dossierCards = analyzerPanel.locator('[data-testid="persona-dossier-card"]');
    await appPage.waitForFunction(
      () => document.querySelectorAll('[data-testid="persona-dossier-card"]').length === 2,
      null,
      { timeout: 5000 },
    );
    await analyzerPanel.locator('button:has-text("固定 (1)")').click();
    assert.equal(await dossierCards.count(), 1, "Group filter 固定 (1) must show only pinned dossier card");
    await analyzerPanel.locator('button:has-text("全部 (2)")').click();
    assert.equal(await dossierCards.count(), 2, "Group filter 全部 (2) must show both dossier cards");
    await dossierCards.first().locator('button:has-text("编辑")').click();
    await dossierCards.first().locator('input[aria-label="编辑档案标题"]').fill("角色心境 · 修订版");
    await dossierCards.first().locator('button:has-text("保存修改")').click();
    await analyzerPanel.locator('text="角色心境 · 修订版"').waitFor({ state: "visible", timeout: 5000 });
    await appPage.locator('header button:has-text("意识")').click();
    await consciousnessDrawer.waitFor({ state: "hidden", timeout: 5000 });

    // Verify bottom `设定` popover quick `意识引擎` toggle
    await appPage.locator('button[aria-label="打开剧场设定"]').click();
    const quickConsciousnessToggle = appPage.locator('[data-testid="composer-consciousness-toggle"]');
    await quickConsciousnessToggle.waitFor({ state: "visible", timeout: 5000 });
    const wasChecked = await quickConsciousnessToggle.getAttribute("aria-checked");
    await quickConsciousnessToggle.click();
    await appPage.waitForFunction(
      (prev) => document.querySelector('[data-testid="composer-consciousness-toggle"]')?.getAttribute("aria-checked") !== prev,
      wasChecked,
      { timeout: 5000 },
    );
    await quickConsciousnessToggle.click();
    await appPage.locator('button[aria-label="打开剧场设定"]').click();

    // L3e (#226): PC Desktop `TheaterSyncModal` offline SVG QR & WebDAV merge report
    await appPage.locator('[data-testid="topbar-sync-btn"]').click();
    const syncModal = appPage.locator('[data-testid="theater-sync-modal"]');
    await syncModal.waitFor({ state: "visible", timeout: 5000 });
    const qrSvg = syncModal.locator('[data-testid="sync-qr-svg"]');
    await qrSvg.waitFor({ state: "visible", timeout: 5000 });
    const qrPathD = await qrSvg.locator("path").first().getAttribute("d");
    assert.ok(
      qrPathD && qrPathD.startsWith("M") && qrPathD.length > 80,
      `Desktop sync QR SVG must render crisp path geometry, got length=${qrPathD?.length}`,
    );
    await syncModal.locator('[data-testid="sync-tab-webdav"]').click();
    await syncModal.locator('[data-testid="sync-webdav-panel"]').waitFor({ state: "visible", timeout: 5000 });
    await syncModal.locator('button:has-text("立即云端同步")').click();
    const desktopMergeReport = syncModal.locator('[data-testid="sync-merge-report"]');
    await desktopMergeReport.waitFor({ state: "visible", timeout: 5000 });
    const desktopMergeText = await desktopMergeReport.innerText();
    assert.ok(
      desktopMergeText.includes("合并存档：3") && desktopMergeText.includes("保留双端分支：1"),
      `Desktop WebDAV sync report must surface mergedSessions & preservedBranches, got: ${desktopMergeText}`,
    );
    await appPage.keyboard.press("Escape");
    await syncModal.waitFor({ state: "hidden", timeout: 5000 });

    // L4. Friendly collapsible sandbox diagnostics bar (`详情 ▾` + `重试`)
    await appPage.waitForFunction(
      () => /张图片加载失败|项脚本兼容提示/.test(document.body.innerText),
      null,
      { timeout: 10000 },
    );
    const diagToggle = appPage.locator('button[aria-expanded]:has-text("详情")');
    await diagToggle.waitFor({ state: "visible", timeout: 5000 });
    const collapsedDiagText = await diagToggle.locator("..").innerText();
    assert.ok(
      collapsedDiagText.includes("脚本兼容提示") || collapsedDiagText.includes("张图片加载失败"),
      `Collapsed diagnostics must show friendly summary, got: ${collapsedDiagText}`,
    );
    assert.ok(
      !collapsedDiagText.includes("未实现 API："),
      "Collapsed diagnostics must hide raw API list until 「详情」 is expanded",
    );
    await diagToggle.click();
    const collapseToggle = appPage.locator('button[aria-expanded="true"]:has-text("收起")');
    await collapseToggle.waitFor({ state: "visible", timeout: 5000 });
    const expandedPanel = collapseToggle.locator("../../..");
    const expandedText = await expandedPanel.innerText();
    assert.ok(
      expandedText.includes("smokeUnsupportedMethod") || expandedText.includes("资源加载失败"),
      `Expanded diagnostics must show raw error details, got: ${expandedText}`,
    );
    const retryBtn = expandedPanel.locator('button:has-text("重试")');
    if (await retryBtn.isVisible()) {
      await retryBtn.click();
    }

    // L5. Sparks direction chip selection, loading & per-(turnId, direction) cache hit
    const sparksBtn = appPage.locator('button:has-text("续写灵感")');
    await sparksBtn.click();
    const emotionChip = appPage.locator('button:has-text("情感拉近")');
    await emotionChip.waitFor({ state: "visible", timeout: 5000 });
    await emotionChip.click();
    await appPage.locator('button:has-text("[情感拉近] 主动握住她的手")').waitFor({ state: "visible", timeout: 5000 });
    const sparksAfterFirst = await appPage.evaluate(() => window.__theaterSmokeCounters.sparksCalls);
    assert.equal(sparksAfterFirst, 1, "Clicking uncached direction chip must call theater_generate_sparks once");
    await appPage.locator('button:has-text("综合")').click();
    await emotionChip.click();
    await appPage.locator('button:has-text("[情感拉近] 主动握住她的手")').waitFor({ state: "visible", timeout: 5000 });
    const sparksAfterCached = await appPage.evaluate(() => window.__theaterSmokeCounters.sparksCalls);
    assert.equal(sparksAfterCached, 1, "Switching back to cached direction chip must NOT re-call theater_generate_sparks");
    await appPage.keyboard.press("Escape");

    // L6. Modern composer input + 发送 -> 停止 flow
    const textarea = appPage.locator(".theater-stationery-textarea");
    await textarea.fill("上前向她打招呼");
    const sendBtn = appPage.locator(".theater-modern-send-btn");
    assert.equal(await sendBtn.isDisabled(), false, "Modern send button must enable once text is entered");
    await sendBtn.click();
    const stopBtn = appPage.locator(".theater-modern-stop-btn");
    await stopBtn.waitFor({ state: "visible", timeout: 5000 });
    await stopBtn.click();
    await sendBtn.waitFor({ state: "visible", timeout: 5000 });
    const sendCancelCounters = await appPage.evaluate(() => window.__theaterSmokeCounters);
    assert.equal(sendCancelCounters.sendCalls, 1, "Send button must trigger theater_send_turn");
    assert.equal(sendCancelCounters.cancelCalls, 1, "Stop button must trigger theater_cancel_turn");

    // L7. Switch to dark cyber card via 「目录」 and verify adaptive dark palette (`data-adaptive-dark="1"`)
    await appPage.locator('button:has-text("目录")').click();
    const cyberContinueBtn = appPage.locator('button[title*="赛博终端"]:has-text("继续")');
    await cyberContinueBtn.waitFor({ state: "visible", timeout: 5000 });
    await cyberContinueBtn.click();
    await appPage.waitForFunction(
      () => document.querySelector(".theater-stage-root")?.getAttribute("data-adaptive-dark") === "1",
      null,
      { timeout: 10000 },
    );
    const darkStageState = await appPage.evaluate(() => {
      const root = document.querySelector(".theater-stage-root");
      return {
        adaptiveDark: root?.getAttribute("data-adaptive-dark"),
        cardIsDarkVar: root?.style.getPropertyValue("--card-is-dark").trim(),
        accent: root?.style.getPropertyValue("--card-accent").trim(),
        accentInk: root?.style.getPropertyValue("--card-accent-ink").trim(),
      };
    });
    assert.equal(darkStageState.adaptiveDark, "1");
    assert.equal(darkStageState.cardIsDarkVar, "1");
    assert.ok(darkStageState.accent && darkStageState.accentInk, "Dark card must populate --card-accent & --card-accent-ink");
    const hydrateCountersAfterSwitch = await appPage.evaluate(() => window.__theaterSmokeCounters);
    assert.ok(
      hydrateCountersAfterSwitch.getCardCalls >= 1,
      `Switching to slim card 赛博终端 must hydrate full card via theater_card, got: ${JSON.stringify(hydrateCountersAfterSwitch)}`,
    );

    // Verify sub-panels switch cleanly to dark neutral slate on dark adaptive cards
    await appPage.locator('button[aria-label="打开剧场设定"]').click();
    const darkSettingsBg = await appPage
      .locator(".grimoire-sheet.theater-subpanel")
      .first()
      .evaluate((el) => getComputedStyle(el).backgroundColor);
    assert.equal(
      darkSettingsBg,
      "rgb(27, 29, 34)",
      `剧场设定 popover must use dark neutral slate (#1B1D22) on dark adaptive card, got: ${darkSettingsBg}`,
    );
    await appPage.locator('button[aria-label="打开剧场设定"]').click();

    // L7b. Dark-mode 藏书阁 contrast audit (#144): unselected preset title, 4 style cards,
    // and selected preset card + badges must all have dark bg (lum < 0.25) and bright text (lum > 0.45).
    await appPage.locator('header button:has-text("藏书阁")').click();
    const darkCodex = appPage.locator(".theater-codex-surface").first();
    await darkCodex.waitFor({ state: "visible", timeout: 5000 });
    await darkCodex.locator('text="Meowssiah-2.1.9-3"').first().waitFor({ state: "visible", timeout: 5000 });
    const darkCodexContrast = await appPage.evaluate(() => {
      const parseRgb = (str) => {
        const m = String(str || "").match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/i);
        if (!m) return null;
        return { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]), a: m[4] === undefined ? 1 : Number(m[4]) };
      };
      const lum = (rgb) => {
        const lin = (c) => {
          const s = c / 255;
          return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
      };
      const effectiveBgLum = (el) => {
        let cur = el;
        while (cur && cur instanceof Element) {
          const rgb = parseRgb(getComputedStyle(cur).backgroundColor);
          if (rgb && rgb.a >= 0.35) return { lum: lum(rgb), raw: getComputedStyle(cur).backgroundColor };
          cur = cur.parentElement;
        }
        return { lum: 1, raw: "transparent" };
      };
      const codex = document.querySelector(".theater-codex-surface");
      const findByText = (txt) =>
        Array.from(codex.querySelectorAll("*")).find(
          (el) => el.children.length === 0 && (el.textContent || "").trim() === txt,
        );
      const probe = (txt) => {
        const el = findByText(txt);
        if (!el) return { found: false, txt };
        const colorStr = getComputedStyle(el).color;
        const colorRgb = parseRgb(colorStr);
        const bg = effectiveBgLum(el);
        return {
          found: true,
          txt,
          color: colorStr,
          textLum: colorRgb ? Number(lum(colorRgb).toFixed(3)) : -1,
          bg: bg.raw,
          bgLum: Number(bg.lum.toFixed(3)),
        };
      };
      const selectedBtn = Array.from(codex.querySelectorAll("button")).find((b) =>
        (b.textContent || "").includes("Meowssiah-2.1.9-3"),
      );
      const selectedBg = selectedBtn ? effectiveBgLum(selectedBtn) : { lum: 1, raw: "missing" };
      return {
        selectedCardBgLum: Number(selectedBg.lum.toFixed(3)),
        selectedCardBg: selectedBg.raw,
        unselectedTitle: probe("TRANS-AM-v1.4.1.2"),
        selectedTitle: probe("Meowssiah-2.1.9-3"),
        badgeSession: probe("📌 本场"),
        badgeSpreset: probe("✦ SPreset"),
        badgeTool: probe("工具 1"),
        style1: probe("克制稳重"),
        style2: probe("文采均衡"),
        style3: probe("戏剧张力"),
        style4: probe("思考长文"),
      };
    });
    assert.ok(
      darkCodexContrast.selectedCardBgLum < 0.25,
      `Dark Codex selected preset card must have dark background (lum < 0.25), got: ${JSON.stringify(darkCodexContrast)}`,
    );
    for (const key of [
      "unselectedTitle",
      "selectedTitle",
      "badgeSession",
      "badgeSpreset",
      "badgeTool",
      "style1",
      "style2",
      "style3",
      "style4",
    ]) {
      const item = darkCodexContrast[key];
      assert.ok(
        item.found && item.bgLum < 0.25 && item.textLum > 0.45,
        `Dark Codex item ${key} must have dark bg (lum < 0.25) and bright readable text (lum > 0.45), got: ${JSON.stringify(item)}`,
      );
    }
    await appPage.locator('header button:has-text("藏书阁")').click();

    // L7c. Verify frameless default-expanded TavernCompat status panel (`视图 · 原版`),
    // zero `本幕状态档案` header, external micro-bars sitting cleanly above their widget bodies,
    // switching to `羊皮纸档案` renders `<TheaterStatusDossierFooter>` (`.theater-status-card` +
    // `卡内原版面板` return button) with readable dark contrast, and empty-state QR pill is hidden
    // in the bottom toolbar while `快捷指令 (酒馆 QR)` remains accessible inside `设定`.
    const framelessStatusPanel = appPage.locator('[data-testid="tavern-frameless-status-panel"]');
    await framelessStatusPanel.waitFor({ state: "visible", timeout: 5000 });
    await framelessStatusPanel.locator('iframe[title="赛博状态栏"]').waitFor({ state: "visible", timeout: 5000 });
    const dualUiAudit = await appPage.evaluate(() => {
      const inlineBar = document.querySelector('[data-testid="widget-external-bar"]');
      const inlineBarRow = inlineBar?.parentElement;
      const inlineBody = inlineBarRow?.nextElementSibling;
      const inlineBarRect = inlineBar?.getBoundingClientRect();
      const inlineBodyRect = inlineBody?.getBoundingClientRect();

      const statusPanel = document.querySelector('[data-testid="tavern-frameless-status-panel"]');
      const statusBar = statusPanel?.querySelector('[data-testid="status-widget-external-bar"]');
      const statusBarRow = statusBar?.parentElement;
      const statusBody = statusBarRow?.nextElementSibling;
      const statusBarRect = statusBar?.getBoundingClientRect();
      const statusBodyRect = statusBody?.getBoundingClientRect();

      const statusHeaderBtns = Array.from(document.querySelectorAll("button")).filter((b) =>
        (b.textContent || "").includes("本幕状态档案"),
      );
      const toolbarStatusBtns = Array.from(document.querySelectorAll("button")).filter(
        (b) => (b.textContent || "").trim().startsWith("状态档案") && !b.textContent?.includes("本幕状态档案"),
      );
      const hasStatusIframe = Boolean(statusPanel?.querySelector('iframe[title="赛博状态栏"]'));
      const hasGrimoireCard = Boolean(document.querySelector(".theater-status-card"));
      const emptyQrBtnCount = document.querySelectorAll('[data-testid="composer-quick-reply-btn"]').length;
      return {
        hasInlineBar: Boolean(inlineBarRect && inlineBodyRect),
        inlineBarAboveBody: Boolean(inlineBarRect && inlineBodyRect && inlineBarRect.bottom <= inlineBodyRect.top + 1),
        hasStatusBar: Boolean(statusBarRect && statusBodyRect),
        statusBarAboveBody: Boolean(statusBarRect && statusBodyRect && statusBarRect.bottom <= statusBodyRect.top + 1),
        statusHeaderCount: statusHeaderBtns.length,
        toolbarDuplicateCount: toolbarStatusBtns.length,
        hasStatusIframe,
        hasGrimoireCard,
        emptyQrBtnCount,
      };
    });
    assert.ok(
      dualUiAudit.hasInlineBar &&
        dualUiAudit.inlineBarAboveBody &&
        dualUiAudit.hasStatusBar &&
        dualUiAudit.statusBarAboveBody &&
        dualUiAudit.statusHeaderCount === 0 &&
        dualUiAudit.toolbarDuplicateCount === 0 &&
        dualUiAudit.hasStatusIframe &&
        !dualUiAudit.hasGrimoireCard,
      `TavernCompat frameless status panel must mount iframe[title="赛博状态栏"] expanded immediately with status-widget-external-bar above it and zero 本幕状态档案 header, got: ${JSON.stringify(dualUiAudit)}`,
    );
    assert.equal(
      dualUiAudit.emptyQrBtnCount,
      0,
      `Empty-state bottom toolbar must hide [data-testid="composer-quick-reply-btn"], got count=${dualUiAudit.emptyQrBtnCount}`,
    );

    // Verify `快捷指令 (酒馆 QR)` toggle remains accessible inside `设定` popover when empty
    await appPage.locator('button[aria-label="打开剧场设定"]').click();
    const settingsQrToggle = appPage.locator('[data-testid="settings-quick-reply-toggle"]');
    await settingsQrToggle.waitFor({ state: "visible", timeout: 5000 });
    assert.ok(
      (await settingsQrToggle.innerText()).includes("快捷指令"),
      `settings-quick-reply-toggle must render 快捷指令 label inside 设定 popover`,
    );
    await appPage.locator('button[aria-label="打开剧场设定"]').click();

    // Switch from frameless card panel -> 羊皮纸档案 (<TheaterStatusDossierFooter>)
    await framelessStatusPanel.hover();
    await appPage.locator('[data-testid="status-widget-external-bar"] button:has-text("羊皮纸档案")').click();
    await appPage.locator(".theater-status-card").first().waitFor({ state: "visible", timeout: 5000 });
    const cardHtmlReturnBtn = appPage.locator('button:has-text("卡内原版面板")');
    await cardHtmlReturnBtn.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      await framelessStatusPanel.count(),
      0,
      "Switching to 羊皮纸档案 must replace frameless status panel with TheaterStatusDossierFooter",
    );
    const darkStatusContrast = await appPage.evaluate(() => {
      const parseRgb = (str) => {
        const m = String(str || "").match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/i);
        if (!m) return null;
        return { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]), a: m[4] === undefined ? 1 : Number(m[4]) };
      };
      const lum = (rgb) => {
        const lin = (c) => {
          const s = c / 255;
          return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
      };
      const effectiveBg = (el) => {
        const layers = [];
        let cur = el;
        while (cur && cur instanceof Element) {
          const rgb = parseRgb(getComputedStyle(cur).backgroundColor);
          if (rgb && rgb.a > 0) {
            layers.push(rgb);
            if (rgb.a >= 0.99) break;
          }
          cur = cur.parentElement;
        }
        // Composite top-to-bottom over dark base
        let r = 27, g = 29, b = 34;
        for (let i = layers.length - 1; i >= 0; i--) {
          const l = layers[i];
          r = l.r * l.a + r * (1 - l.a);
          g = l.g * l.a + g * (1 - l.a);
          b = l.b * l.a + b * (1 - l.a);
        }
        return { lum: Number(lum({ r, g, b }).toFixed(3)), raw: getComputedStyle(el).backgroundColor };
      };
      const card = document.querySelector(".theater-status-card");
      const textValEl = Array.from(card.querySelectorAll(".theater-status-field-value")).find((el) =>
        (el.textContent || "").includes("神经链路稳定运行中"),
      );
      const pillEl = card.querySelector(".theater-status-pill");
      const probe = (el) => {
        if (!el) return { found: false };
        const colorRgb = parseRgb(getComputedStyle(el).color);
        const bg = effectiveBg(el);
        return {
          found: true,
          text: (el.textContent || "").trim(),
          textLum: colorRgb ? Number(lum(colorRgb).toFixed(3)) : -1,
          bgLum: bg.lum,
          bgRaw: bg.raw,
        };
      };
      return {
        textVal: probe(textValEl),
        pill: probe(pillEl),
      };
    });
    assert.ok(
      darkStatusContrast.textVal.found &&
        darkStatusContrast.textVal.bgLum < 0.25 &&
        darkStatusContrast.textVal.textLum > 0.45,
      `Dark TheaterStatusCard text value must have high contrast (bgLum<0.25, textLum>0.45), got: ${JSON.stringify(darkStatusContrast.textVal)}`,
    );
    assert.ok(
      darkStatusContrast.pill.found &&
        darkStatusContrast.pill.bgLum < 0.25 &&
        darkStatusContrast.pill.textLum > 0.45,
      `Dark TheaterStatusCard pill badge must have dark translucent fill & bright text (bgLum<0.25, textLum>0.45), got: ${JSON.stringify(darkStatusContrast.pill)}`,
    );

    // L7d. Open `视图 ▾` popover and verify quick `A- / 16.5px / A+` font size controls update prose fontSize
    const viewBtn = appPage.locator('header button[aria-expanded]:has-text("视图")');
    await viewBtn.click();
    const fontResetBtn = appPage.locator('button[aria-label="重置正文字号"]');
    await fontResetBtn.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      (await fontResetBtn.innerText()).trim(),
      "16.5px",
      "Default prose font size in 视图 popover must be 16.5px",
    );
    const readProseFontPx = () =>
      appPage.evaluate(() => {
        const el = document.querySelector(".theater-manuscript-para");
        return el ? parseFloat(getComputedStyle(el).fontSize) : 0;
      });
    const basePx = await readProseFontPx();
    assert.equal(basePx, 16.5, `Initial computed prose fontSize must be 16.5px, got ${basePx}`);
    await appPage.locator('button[aria-label="增大正文字号"]').click();
    assert.equal((await fontResetBtn.innerText()).trim(), "17.5px");
    assert.equal(await readProseFontPx(), 17.5, "Clicking A+ must visibly increase prose fontSize to 17.5px");
    await appPage.locator('button[aria-label="减小正文字号"]').click();
    assert.equal((await fontResetBtn.innerText()).trim(), "16.5px");
    assert.equal(await readProseFontPx(), 16.5, "Clicking A- must visibly decrease prose fontSize back to 16.5px");

    // L7e (#160): Enable stream mode in 视图 popover on 10-turn sess_cyber and verify 6-floor initial history window
    // renders `↑ 加载更早 3 幕` and expands older floors on click.
    await appPage.locator('button:has-text("单页模式")').click();
    await viewBtn.click();
    const loadOlderBtn = appPage.locator('button:has-text("加载更早 3 幕")');
    await loadOlderBtn.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      await appPage.locator("text=历史巡检记录第 1 幕").count(),
      0,
      "Initial 6-floor stream history window must not mount floor 1 of 9 historical floors",
    );
    await loadOlderBtn.click();
    await loadOlderBtn.waitFor({ state: "hidden", timeout: 5000 });
    await appPage.locator("text=历史巡检记录第 1 幕").waitFor({ state: "visible", timeout: 5000 });

    // L7f (#166 + #212): Theater Narrative Reader Bar on dark adaptive surface —
    // verifies dark contrast, parallel background serial GPU prefetch across [narration0, narration1, dialogue2, dialogue3],
    // strict maxConcurrentIndexTts === 1, standby <audio preload="auto"> creation, and clean release on stop.
    await appPage.evaluate(() => {
      window.__theaterSmokeCounters.ttsCalls.length = 0;
      window.__theaterSmokeCounters.inFlightIndexTts = 0;
      window.__theaterSmokeCounters.maxConcurrentIndexTts = 0;
      window.__theaterSmokeCounters.createdAudios.length = 0;
    });
    const darkReadBtn = appPage.locator('button:has-text("朗读")').first();
    await darkReadBtn.click();
    await readerBar.waitFor({ state: "visible", timeout: 5000 });
    await appPage.waitForFunction(
      () => {
        const calls = window.__theaterSmokeCounters.ttsCalls;
        return (
          calls.some((c) => c.provider === "indextts25-native" && c.text.includes("别动")) &&
          calls.some((c) => c.provider === "indextts25-native" && c.text.includes("红成这样"))
        );
      },
      null,
      { timeout: 5000 },
    );
    const gpuPrefetchCheck = await appPage.evaluate(() => ({
      progress: document.querySelector('[data-testid="reader-progress"]')?.textContent?.trim() || "",
      maxConcurrentIndexTts: window.__theaterSmokeCounters.maxConcurrentIndexTts,
      standbyAutoCount: window.__theaterSmokeCounters.createdAudios.filter((a) => a.preload === "auto").length,
      ttsCalls: window.__theaterSmokeCounters.ttsCalls.map((c) => ({ provider: c.provider, text: c.text })),
    }));
    assert.equal(
      gpuPrefetchCheck.progress,
      "1 / 4",
      `Both upcoming dialogue GPU segments must prefetch while narration0 (1 / 4) is still playing, got: ${JSON.stringify(gpuPrefetchCheck)}`,
    );
    assert.equal(
      gpuPrefetchCheck.maxConcurrentIndexTts,
      1,
      `GPU prefetch queue must stay strictly serial (maxConcurrentIndexTts === 1), got: ${JSON.stringify(gpuPrefetchCheck)}`,
    );
    assert.ok(
      gpuPrefetchCheck.standbyAutoCount >= 1,
      `Standby <audio preload='auto'> must be preloaded for seg[index+1] while seg[0] plays, got: ${JSON.stringify(gpuPrefetchCheck)}`,
    );
    const darkReaderStyle = await readerBar.evaluate((el) => {
      const parseRgb = (str) => {
        const m = String(str || "").match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/i);
        return m ? { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]) } : null;
      };
      const lum = (rgb) => {
        const lin = (c) => {
          const s = c / 255;
          return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
      };
      const cs = getComputedStyle(el);
      const bg = parseRgb(cs.backgroundColor);
      const fg = parseRgb(cs.color);
      return {
        bgRaw: cs.backgroundColor,
        fgRaw: cs.color,
        bgLum: bg ? Number(lum(bg).toFixed(3)) : 1,
        fgLum: fg ? Number(lum(fg).toFixed(3)) : 0,
      };
    });
    assert.ok(
      darkReaderStyle.bgLum < 0.25 && darkReaderStyle.fgLum > 0.55,
      `Dark adaptive TheaterReaderBar must have dark bg (<0.25) and bright text (>0.55), got: ${JSON.stringify(darkReaderStyle)}`,
    );
    await readerBar.locator('button[aria-label="声线设置"]').click();
    const darkVoicePopover = appPage.locator('[data-testid="reader-voice-popover"]');
    await darkVoicePopover.waitFor({ state: "visible", timeout: 5000 });
    const darkPopoverMetrics = await darkVoicePopover.evaluate((el) => {
      const parseRgb = (str) => {
        const m = String(str || "").match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/i);
        return m ? { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]) } : null;
      };
      const lum = (rgb) => {
        const lin = (c) => {
          const s = c / 255;
          return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
      };
      const cs = getComputedStyle(el);
      const bg = parseRgb(cs.backgroundColor);
      const fg = parseRgb(cs.color);
      return {
        bgLum: bg ? Number(lum(bg).toFixed(3)) : 1,
        fgLum: fg ? Number(lum(fg).toFixed(3)) : 0,
        overflow: el.scrollWidth - el.clientWidth,
      };
    });
    assert.ok(
      darkPopoverMetrics.bgLum < 0.25 && darkPopoverMetrics.fgLum > 0.55 && darkPopoverMetrics.overflow <= 2,
      `Dark adaptive Reader voice popover must have dark bg, bright text, and no horizontal overflow, got: ${JSON.stringify(darkPopoverMetrics)}`,
    );
    await readerBar.locator('button[aria-label="关闭朗读栏"]').click();
    await readerBar.waitFor({ state: "hidden", timeout: 5000 });
    const releasedAudios = await appPage.evaluate(() =>
      window.__theaterSmokeCounters.createdAudios.every((a) => a.paused),
    );
    assert.equal(releasedAudios, true, "Stopping Reader must pause & release both active and standby <audio> elements");

    // L7g (#206 + Bundle C): Standalone Consciousness (`意识`) drawer in dark adaptive mode — dark bg + readable text
    await appPage.locator('header button:has-text("意识")').click();
    const darkConsciousnessDrawer = appPage.locator('[data-testid="consciousness-drawer"]');
    await darkConsciousnessDrawer.waitFor({ state: "visible", timeout: 5000 });
    await darkConsciousnessDrawer.locator('[data-testid="persona-analyzer-panel"]').waitFor({ state: "visible", timeout: 5000 });
    const darkNotesContrast = await darkConsciousnessDrawer.evaluate((el) => {
      const parseRgb = (str) => {
        const m = String(str || "").match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/i);
        return m ? { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]) } : null;
      };
      const lum = (rgb) => {
        const lin = (c) => {
          const s = c / 255;
          return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
      };
      const cs = getComputedStyle(el);
      const bg = parseRgb(cs.backgroundColor);
      const fg = parseRgb(cs.color);
      return {
        bgLum: bg ? Number(lum(bg).toFixed(3)) : 1,
        fgLum: fg ? Number(lum(fg).toFixed(3)) : 0,
      };
    });
    assert.ok(
      darkNotesContrast.bgLum < 0.25 && darkNotesContrast.fgLum > 0.45,
      `Dark adaptive 意识 drawer must have dark bg (<0.25) and bright text (>0.45), got: ${JSON.stringify(darkNotesContrast)}`,
    );
    await appPage.keyboard.press("Escape");
    await darkConsciousnessDrawer.waitFor({ state: "hidden", timeout: 5000 });

    // L7g-2: Prominent 状态栏 button on TheaterChapterBar toggles the unified right Status Wing
    // with clear source distinction (`卡内原版` vs `剧场账簿`).
    const chapterStatusBtn = appPage.locator('[data-testid="chapter-status-dock-btn"]');
    await chapterStatusBtn.waitFor({ state: "visible", timeout: 5000 });
    await chapterStatusBtn.click();
    const statusWing = appPage.locator('aside[aria-label="卡内仪表盘与世界账簿翼栏"]');
    await statusWing.waitFor({ state: "visible", timeout: 5000 });
    const wingText = await statusWing.innerText();
    assert.ok(
      wingText.includes("卡内原版") && wingText.includes("剧场账簿"),
      `Unified right status wing must clearly distinguish 卡内原版 vs 剧场账簿, got: ${wingText}`,
    );
    await chapterStatusBtn.click();
    await statusWing.waitFor({ state: "hidden", timeout: 5000 });

    // L7h: Right-click inside a 藏书阁 text field opens the themed edit menu (no native Chromium menu)
    await appPage.locator('header button:has-text("藏书阁")').click();
    const codexFilter = appPage.locator('input[placeholder*="筛选预设卷名"]').first();
    await codexFilter.waitFor({ state: "visible", timeout: 5000 });
    await codexFilter.fill("Meow");
    // Let the filtered preset list settle so a late list scroll cannot close the menu mid-check.
    await appPage.waitForTimeout(400);
    const editMenu = appPage.locator('[role="menu"]');
    let nativeMenuPrevented = false;
    for (let attempt = 0; attempt < 3; attempt++) {
      nativeMenuPrevented = await codexFilter.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const ev = new MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          clientX: r.left + 12,
          clientY: r.top + r.height / 2,
        });
        el.dispatchEvent(ev);
        return ev.defaultPrevented;
      });
      if (await editMenu.isVisible()) break;
      await appPage.waitForTimeout(200);
      if (await editMenu.isVisible()) break;
    }
    assert.equal(nativeMenuPrevented, true, "Theater text fields must suppress the native Chromium context menu");
    await editMenu.waitFor({ state: "visible", timeout: 3000 });
    const editMenuLabels = await editMenu.locator('[role="menuitem"]').allInnerTexts();
    for (const label of ["撤销", "剪切", "复制", "粘贴", "全选"]) {
      assert.ok(
        editMenuLabels.some((t) => t.includes(label)),
        `Themed edit menu must contain ${label}, got: ${JSON.stringify(editMenuLabels)}`,
      );
    }
    await editMenu.locator('[role="menuitem"]:has-text("全选")').click();
    const filterSelection = await codexFilter.evaluate((el) => [el.selectionStart, el.selectionEnd, document.activeElement === el]);
    assert.deepEqual(filterSelection, [0, 4, true], `全选 must select the field text and keep focus, got: ${JSON.stringify(filterSelection)}`);
    await codexFilter.fill("");
    // Non-text inputs (e.g. checkbox / range) and blank sub-panel surfaces must suppress Chromium's native context menu.
    const nonTextInputPrevented = await appPage.evaluate(() => {
      const cb = document.createElement("input");
      cb.type = "checkbox";
      document.querySelector(".theater-stage-root")?.appendChild(cb);
      const ev = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 300, clientY: 300 });
      cb.dispatchEvent(ev);
      const prevented = ev.defaultPrevented;
      cb.remove();
      return prevented;
    });
    assert.equal(nonTextInputPrevented, true, "Non-text <input type=checkbox> must suppress native contextmenu");

    // L7i (Bundles Z & W): Inside dark adaptive Codex — verify:
    // (1) Worldbook `词条正文` defaults to font-sans with 正文/等宽 toggle & wbScrollMapRef per-entry scroll memory;
    // (2) `墨韵排版` dark preview (`typography-preview-box`) renders high-contrast dark surface + parchment toggle;
    // (3) Radix `<Select tone="auto">` renders a dark-toned portal (`data-tone="dark"`).
    await appPage.locator('.theater-codex-surface button:has-text("世界书 (")').click();
    await appPage.locator('.theater-codex-surface button:has-text("霓虹都市档案书")').click();
    const wbTextarea = appPage.locator('textarea[placeholder="输入该世界书词条注入给模型的设定内容……"]');
    await wbTextarea.waitFor({ state: "visible", timeout: 5000 });
    const wbInitialClass = await wbTextarea.getAttribute("class");
    assert.ok(
      wbInitialClass?.includes("font-sans") && !wbInitialClass?.includes("font-mono"),
      `Worldbook 词条正文 must default to comfortable font-sans, got class: ${wbInitialClass}`,
    );
    const wbFontToggleBtn = appPage
      .locator('.theater-codex-surface button[title*="切换为等宽字体"]')
      .first();
    await wbFontToggleBtn.waitFor({ state: "visible", timeout: 3000 });
    assert.equal((await wbFontToggleBtn.innerText()).trim(), "正文");
    await wbFontToggleBtn.click();
    const wbMonoClass = await wbTextarea.getAttribute("class");
    assert.ok(
      wbMonoClass?.includes("font-mono"),
      `Clicking 正文 toggle must switch Worldbook textarea to font-mono, got class: ${wbMonoClass}`,
    );
    await appPage.locator('.theater-codex-surface button[title*="切换为正文无衬线字体"]').first().click();

    // Per-entry scroll position memory (wbScrollMapRef)
    await wbTextarea.evaluate((el) => {
      el.scrollTop = 210;
      el.dispatchEvent(new Event("scroll", { bubbles: true }));
    });
    const scrolledAlpha = await wbTextarea.evaluate((el) => el.scrollTop);
    assert.ok(scrolledAlpha >= 100, `Expected entry alpha textarea to scroll, got scrollTop=${scrolledAlpha}`);
    await appPage.locator('.theater-codex-surface button:has-text("旧城地铁回路")').click();
    await appPage.waitForTimeout(80);
    const unseenBetaScroll = await wbTextarea.evaluate((el) => el.scrollTop);
    assert.equal(
      unseenBetaScroll,
      0,
      `Switching to an unseen Worldbook entry must reset scrollTop to 0, got ${unseenBetaScroll}`,
    );
    await wbTextarea.evaluate((el) => {
      el.scrollTop = 120;
      el.dispatchEvent(new Event("scroll", { bubbles: true }));
    });
    await appPage.locator('.theater-codex-surface button:has-text("霓虹港区设定")').click();
    await appPage.waitForTimeout(80);
    const restoredAlphaScroll = await wbTextarea.evaluate((el) => el.scrollTop);
    assert.ok(
      Math.abs(restoredAlphaScroll - scrolledAlpha) <= 4,
      `Returning to Worldbook entry alpha must restore saved scrollTop (${scrolledAlpha}), got ${restoredAlphaScroll}`,
    );

    // Dark Codex `墨韵排版` preview high-contrast check + parchment toggle
    await appPage.locator('.theater-codex-surface button:has-text("墨韵排版")').click();
    const typoPreviewBox = appPage.locator('[data-testid="typography-preview-box"]');
    await typoPreviewBox.waitFor({ state: "visible", timeout: 5000 });
    const darkPreviewAudit = await typoPreviewBox.evaluate((el) => {
      const parseRgb = (str) => {
        const m = String(str || "").match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/i);
        return m ? { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]) } : null;
      };
      const lum = (rgb) => {
        const lin = (c) => {
          const s = c / 255;
          return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.722 * 0 + 0.0722 * lin(rgb.b);
      };
      const cs = getComputedStyle(el);
      const bg = parseRgb(cs.backgroundColor);
      const fg = parseRgb(cs.color);
      const firstSpan = el.querySelector("span");
      const spanFg = firstSpan ? parseRgb(getComputedStyle(firstSpan).color) : fg;
      return {
        surface: el.getAttribute("data-preview-surface"),
        bgLum: bg ? Number(lum(bg).toFixed(3)) : 1,
        fgLum: fg ? Number(lum(fg).toFixed(3)) : 0,
        spanLum: spanFg ? Number(lum(spanFg).toFixed(3)) : 0,
      };
    });
    assert.ok(
      darkPreviewAudit.surface === "dark" &&
        darkPreviewAudit.bgLum < 0.15 &&
        darkPreviewAudit.fgLum > 0.45 &&
        darkPreviewAudit.spanLum > 0.35,
      `Dark Codex typography-preview-box must render high-contrast dark surface, got: ${JSON.stringify(darkPreviewAudit)}`,
    );
    await appPage.locator('[data-testid="typography-preview-toggle-parchment"]').click();
    const parchmentPreviewAudit = await typoPreviewBox.evaluate((el) => ({
      surface: el.getAttribute("data-preview-surface"),
      bg: getComputedStyle(el).backgroundColor,
    }));
    assert.equal(parchmentPreviewAudit.surface, "parchment");
    assert.equal(
      parchmentPreviewAudit.bg,
      "rgb(251, 247, 238)",
      `Toggling 羊皮纸实景 inside dark Codex must render authentic #FBF7EE, got: ${JSON.stringify(parchmentPreviewAudit)}`,
    );
    await appPage.locator('[data-testid="typography-preview-toggle-dark"]').click();
    await appPage.locator('header button:has-text("藏书阁")').click();

    // L7j (Bundles X & W): Overlay zero top-bleed gap (`Catalog rect.top === headerRect.bottom`),
    // dark Radix `<Select tone="auto">` portal check, `?` -> `?` help modal toggle, `Ctrl+F` -> `Ctrl+F` search toggle,
    // `Sync` -> `Esc` close, and 1-click TopBar switch from `调优台` / `同步` to `目录`.
    await appPage.locator('header button:has-text("目录")').click();
    const darkCatalogAside = appPage.locator("aside.theater-subpanel").first();
    await darkCatalogAside.waitFor({ state: "visible", timeout: 5000 });
    const catalogFrameGap = await appPage.evaluate(() => {
      const header = document.querySelector(".theater-stage-root header");
      const aside = document.querySelector("aside.theater-subpanel");
      if (!header || !aside) return { ok: false };
      const hr = header.getBoundingClientRect();
      const ar = aside.getBoundingClientRect();
      return { ok: true, headerBottom: hr.bottom, asideTop: ar.top, delta: Math.abs(ar.top - hr.bottom) };
    });
    assert.ok(
      catalogFrameGap.ok && catalogFrameGap.delta <= 2,
      `Catalog overlay must sit flush below TopBar (rect.top === headerRect.bottom ±2px, 0px bleed gap), got: ${JSON.stringify(catalogFrameGap)}`,
    );
    // Open the Radix `<Select tone="auto">` sort combobox inside dark CatalogDrawer and verify dark portal
    const darkCatalogSelect = darkCatalogAside.locator('button[role="combobox"]').first();
    await darkCatalogSelect.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      await darkCatalogSelect.getAttribute("data-tone"),
      "dark",
      "Radix Select with tone='auto' inside dark adaptive Theater must resolve data-tone='dark'",
    );
    await darkCatalogSelect.click();
    const darkSelectPortal = appPage.locator('[data-elaina-select-content="1"]').last();
    await darkSelectPortal.waitFor({ state: "visible", timeout: 5000 });
    assert.equal(
      await darkSelectPortal.getAttribute("data-tone"),
      "dark",
      "Portaled Radix Select Content in dark Theater must resolve data-tone='dark'",
    );
    await appPage.keyboard.press("Escape");
    await darkSelectPortal.waitFor({ state: "hidden", timeout: 3000 });
    assert.equal(
      await darkCatalogAside.isVisible(),
      true,
      "Pressing Escape to close a Radix Select inside Catalog must NOT dismiss Catalog itself",
    );
    await appPage.locator('header button:has-text("目录")').click();
    await darkCatalogAside.waitFor({ state: "hidden", timeout: 5000 });

    // `?` -> `?` opens and closes shortcuts help modal
    await appPage.locator(".theater-manuscript-leaf").first().click({ position: { x: 24, y: 24 } });
    await appPage.keyboard.press("?");
    const helpModalHeading = appPage.getByText("《妮可冒险谭》快捷键与交互速查");
    await helpModalHeading.waitFor({ state: "visible", timeout: 5000 });
    await appPage.keyboard.press("?");
    await helpModalHeading.waitFor({ state: "hidden", timeout: 5000 });

    // `Ctrl+F` -> `Ctrl+F` opens and closes session search bar
    await appPage.keyboard.press("Control+f");
    const searchStrip = appPage.getByText("✦ 篇内检索");
    await searchStrip.waitFor({ state: "visible", timeout: 5000 });
    await appPage.keyboard.press("Control+f");
    await searchStrip.waitFor({ state: "hidden", timeout: 5000 });

    // `Sync` -> `Esc` closes `theater-sync-modal`
    await appPage.locator('[data-testid="topbar-sync-btn"]').click();
    const desktopSyncModal = appPage.locator('[data-testid="theater-sync-modal"]');
    await desktopSyncModal.waitFor({ state: "visible", timeout: 5000 });
    await appPage.keyboard.press("Escape");
    await desktopSyncModal.waitFor({ state: "hidden", timeout: 5000 });

    // 1-click TopBar switch: `预设` -> `目录`, and `同步` -> `目录`
    await appPage.locator('header button[aria-label="预设"]').click();
    const tuningDrawer = appPage.locator('[role="dialog"][aria-label*="当前预设"]');
    await tuningDrawer.waitFor({ state: "visible", timeout: 5000 });
    await appPage.locator('header button:has-text("目录")').click();
    await darkCatalogAside.waitFor({ state: "visible", timeout: 5000 });
    await tuningDrawer.waitFor({ state: "hidden", timeout: 5000 });
    await appPage.locator('header button:has-text("目录")').click();
    await darkCatalogAside.waitFor({ state: "hidden", timeout: 5000 });

    await appPage.locator('[data-testid="topbar-sync-btn"]').click();
    await desktopSyncModal.waitFor({ state: "visible", timeout: 5000 });
    await appPage.locator('header button:has-text("目录")').click();
    await darkCatalogAside.waitFor({ state: "visible", timeout: 5000 });
    await desktopSyncModal.waitFor({ state: "hidden", timeout: 5000 });
    await appPage.locator('header button:has-text("目录")').click();
    await darkCatalogAside.waitFor({ state: "hidden", timeout: 5000 });

    // L8: Minimum 960x620 window — left cluster and right navigation never overlap, every nav button is hit-testable
    await appPage.setViewportSize({ width: 960, height: 620 });
    await appPage.waitForTimeout(250);
    const narrowTopBar = await appPage.evaluate(() => {
      const header = document.querySelector(".theater-stage-root header");
      const [leftCluster, rightCluster] = header ? Array.from(header.children) : [];
      if (!leftCluster || !rightCluster) return { ok: false, reason: "clusters not found" };
      const visibleRight = (el) => {
        const r = el.getBoundingClientRect();
        return r.width > 0 && r.height > 0 ? r.right : -Infinity;
      };
      const leftMaxRight = Math.max(...Array.from(leftCluster.querySelectorAll("button, h1, span")).map(visibleRight));
      const rightMinLeft = rightCluster.getBoundingClientRect().left;
      const blocked = Array.from(rightCluster.querySelectorAll("button"))
        .map((btn) => {
          const r = btn.getBoundingClientRect();
          const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
          return hit && (hit === btn || btn.contains(hit)) ? null : (btn.getAttribute("aria-label") || btn.textContent || "").trim();
        })
        .filter(Boolean);
      return { ok: true, leftMaxRight, rightMinLeft, gap: rightMinLeft - leftMaxRight, blocked };
    });
    assert.ok(narrowTopBar.ok, `Narrow top bar probe failed: ${JSON.stringify(narrowTopBar)}`);
    assert.ok(
      narrowTopBar.gap >= 8 && narrowTopBar.blocked.length === 0,
      `960px Theater top bar must keep >= 8px between clusters with all nav buttons clickable, got: ${JSON.stringify(narrowTopBar)}`,
    );
    await appPage.setViewportSize({ width: 1280, height: 860 });

    // L9: Every sandbox iframe owner color-scheme matches its document's used scheme
    // (a mismatch makes Chromium paint an opaque white/black canvas behind the card).
    const sandboxFrames = appPage.frames().filter((fr) => fr.url().includes("/sandbox/host.html"));
    for (const fr of sandboxFrames) {
      const owner = await fr.frameElement();
      const ownerScheme = await owner.evaluate((el) => getComputedStyle(el).colorScheme);
      const innerScheme = await fr.evaluate(() => getComputedStyle(document.documentElement).colorScheme);
      const norm = (s) => (s === "dark" ? "dark" : "light");
      assert.equal(
        norm(ownerScheme),
        norm(innerScheme),
        `Sandbox iframe owner color-scheme (${ownerScheme}) must match its document (${innerScheme}) at ${fr.url()}`,
      );
    }

    assert.deepEqual(pageErrors, [], `Split TheaterWindow smoke must have 0 uncaught pageerror exceptions, got: ${pageErrors.join("; ")}`);

    await appContext.close();

    // Scenario M (#130): Meowssiah Cat Oracle exact `parentWindow = window.parent` pattern inside
    // an opaque cross-origin `sandbox="allow-scripts"` iframe (where real `window.parent.HTMLTextAreaElement`
    // throws SecurityError!), testing BOTH `直接发送` (`/send`, 0 `/setinput`) and `增量填入` (`/setinput`),
    // `parentDocument.querySelectorAll('iframe')`, and `SillyTavern.saveSettingsDebounced()` (0 missingApis).
    const meowssiahHtml = `
      <div id="cat-oracle">
        <button id="opt-send" type="button">直接发送选项</button>
        <button id="opt-append-1" type="button">增量填入一</button>
        <button id="opt-append-2" type="button">增量填入二</button>
        <button id="opt-toggle" type="button">切换模式</button>
        <div id="oracle-status"></div>
      </div>
      <script>
        function closeOptionFrame() {
          const parentDocument = window.parent?.document;
          const iframes = parentDocument?.querySelectorAll('iframe') || [];
          return Array.from(iframes).length;
        }
        function handleSelect(choiceText, mode) {
          const parentDocument = window.parent?.document;
          const textarea = parentDocument?.getElementById('send_textarea');
          if (!textarea) throw new Error('missing send_textarea');
          const parentWindow = window.parent;
          const textareaPrototype = parentWindow?.HTMLTextAreaElement?.prototype || HTMLTextAreaElement.prototype;
          const valueSetter = Object.getOwnPropertyDescriptor(textareaPrototype, 'value')?.set;
          const prev = textarea.value || '';
          const nextValue = mode === 'append' && prev.trim() ? prev.trim() + '\\n' + choiceText : choiceText;
          if (valueSetter) valueSetter.call(textarea, nextValue);
          else textarea.value = nextValue;
          const ParentEvent = parentWindow?.Event || Event;
          textarea.dispatchEvent(new ParentEvent('input', { bubbles: true }));
          if (mode === 'send') {
            const sendButton = parentDocument.getElementById('send_but');
            sendButton.click();
          }
          const iframeCount = closeOptionFrame();
          document.getElementById('oracle-status').textContent = mode + ':' + nextValue + ':iframes=' + iframeCount;
        }
        document.getElementById('opt-send').addEventListener('click', () => handleSelect('直接推门而入', 'send'));
        document.getElementById('opt-append-1').addEventListener('click', () => handleSelect('先观察门缝', 'append'));
        document.getElementById('opt-append-2').addEventListener('click', () => handleSelect('再轻声敲门', 'append'));
        document.getElementById('opt-toggle').addEventListener('click', () => {
          const ctx = window.parent?.SillyTavern?.getContext?.();
          ctx.extensionSettings.meowssiahMode = 'append';
          window.parent?.SillyTavern?.saveSettingsDebounced?.();
          ctx.saveSettingsDebounced?.();
        });
      </script>
    `;

    const meowssiahRes = await page.evaluate(
      ({ baseUrl: b, html: cardHtml, seed: s }) => {
        return new Promise((resolveScenario, rejectScenario) => {
          const timeout = setTimeout(() => rejectScenario(new Error("Timeout waiting for Scenario M")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.id = "meowssiah-opaque-frame";
          iframe.setAttribute("sandbox", "allow-scripts");
          iframe.style.width = "100%";
          iframe.style.height = "260px";
          const id = "sc_meowssiah_opaque";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          const slashCommands = [];
          let lastDiagnostics = null;
          let mounted = false;

          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: cardHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                "*",
              );
            } else if (d.type === "elaina_sandbox_diagnostics") {
              lastDiagnostics = d.diagnostics;
              if (!mounted) {
                mounted = true;
              }
            } else if (d.type === "elaina_th_trigger_slash") {
              slashCommands.push(d.command);
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);

          window.__meowssiahState = {
            get mounted() {
              return mounted;
            },
            get slashCommands() {
              return slashCommands;
            },
            get diagnostics() {
              return lastDiagnostics;
            },
            cleanup() {
              clearTimeout(timeout);
              window.removeEventListener("message", onMsg);
            },
          };

          const checkReady = setInterval(() => {
            if (mounted) {
              clearInterval(checkReady);
              resolveScenario({ ready: true });
            }
          }, 30);
        });
      },
      { baseUrl, html: meowssiahHtml, seed },
    );
    assert.equal(meowssiahRes.ready, true);

    const oracleFrame = page.frameLocator("#meowssiah-opaque-frame");
    await oracleFrame.locator("#opt-toggle").click();
    await oracleFrame.locator("#opt-send").click();
    await page.waitForFunction(
      () => window.__meowssiahState.slashCommands.includes("/send 直接推门而入"),
      null,
      { timeout: 5000 },
    );
    // Wait past the 100ms debounce to confirm 直接发送 cancelled /setinput cleanly (no double-fill)
    await page.waitForTimeout(180);
    const afterDirectSend = await page.evaluate(() => ({
      slashCommands: [...window.__meowssiahState.slashCommands],
      diagnostics: window.__meowssiahState.diagnostics,
    }));
    assert.deepEqual(
      afterDirectSend.slashCommands,
      ["/send 直接推门而入"],
      `直接发送 must emit ONLY /send without a stray /setinput, got: ${JSON.stringify(afterDirectSend.slashCommands)}`,
    );

    // Now test 增量填入 (two consecutive clicks incrementally building composer input)
    await oracleFrame.locator("#opt-append-1").click();
    await page.waitForFunction(
      () => window.__meowssiahState.slashCommands.includes("/setinput 先观察门缝"),
      null,
      { timeout: 5000 },
    );
    await oracleFrame.locator("#opt-append-2").click();
    await page.waitForFunction(
      () => window.__meowssiahState.slashCommands.includes("/setinput 先观察门缝\n再轻声敲门"),
      null,
      { timeout: 5000 },
    );
    const finalMeowssiah = await page.evaluate(() => {
      const snap = {
        slashCommands: [...window.__meowssiahState.slashCommands],
        diagnostics: window.__meowssiahState.diagnostics,
      };
      window.__meowssiahState.cleanup();
      return snap;
    });
    assert.deepEqual(
      finalMeowssiah.diagnostics?.scriptErrors ?? [],
      [],
      `Meowssiah Cat Oracle opaque-origin clicks must produce 0 scriptErrors/SecurityError, got: ${JSON.stringify(finalMeowssiah.diagnostics)}`,
    );
    assert.deepEqual(
      finalMeowssiah.diagnostics?.missingApis ?? [],
      [],
      `SillyTavern.saveSettingsDebounced & Cat Oracle must produce 0 missingApis, got: ${JSON.stringify(finalMeowssiah.diagnostics)}`,
    );

    // Scenario N: Virtual parent document/window shim inside opaque-origin iframe exposes full
    // `Document` & `Window` APIs (`doc.createElement('style')`, `parent.document.createElement('div')`,
    // `createTextNode`, `createDocumentFragment`, `createTreeWalker`, `doc.head.append`, `doc.body`,
    // `doc.documentElement`, `doc.defaultView`, `$(window.parent.document).find('#send_textarea')`)
    // without `TypeError: doc.createElement is not a function`.
    const parentDocRes = await runScenario(
      "sc_parent_doc_full_api",
      `<div id="chat"><div class="mes_text">楼层正文</div></div>
      <div id="pdoc-out"></div>
      <script>
        let host = window;
        try {
          if (window.parent.document) host = window.parent;
        } catch {}
        const doc = host.document;
        const style = doc.createElement("style");
        style.id = "pdoc-test-style";
        style.textContent = ".pdoc-box { color: rgb(1, 2, 3); }";
        doc.head.append(style);
        const div = parent.document.createElement("div");
        div.className = "pdoc-box";
        const frag = top.document.createDocumentFragment();
        frag.appendChild(window.parent.document.createTextNode("PDOC_OK"));
        div.appendChild(frag);
        doc.body.appendChild(div);
        const tw = doc.createTreeWalker(doc.getElementById("chat"), NodeFilter.SHOW_TEXT);
        const walked = tw.nextNode()?.nodeValue || "";
        const $ta = window.jQuery(window.parent.document).find("#send_textarea");
        const sym = Symbol.for("elaina_pdoc_test");
        doc.defaultView[sym] = "SYM_OK";
        const csColor = doc.defaultView.getComputedStyle(div).color;
        const hasWorldInfoActivated = window.tavern_events.WORLD_INFO_ACTIVATED === "world_info_activated";
        (async () => {
          await window.TavernHelper.createWorldbook("清理测试书", [
            { id: "e1", name: "TEMP_甲", content: "a" },
            { id: "e2", name: "KEEP_乙", content: "b" },
          ]);
          const delRes = await window.deleteWorldbookEntries(
            "清理测试书",
            (entry) => entry && typeof entry.name === "string" && entry.name.startsWith("TEMP_"),
          );
          const birpcMod = await window.__elainaSafeDynamicImport("https://testingcf.jsdelivr.net/npm/birpc/+esm");
          document.getElementById("pdoc-out").textContent = [
            doc instanceof Document,
            style.isConnected,
            div.textContent,
            walked,
            $ta.length === 1 && $ta[0].id === "send_textarea",
            window[sym],
            csColor,
            Boolean(doc.documentElement),
            doc.querySelectorAll("iframe").length,
            hasWorldInfoActivated,
            delRes.deleted_entries.length === 1 && delRes.worldbook.length === 1,
            typeof birpcMod.createBirpc === "function",
          ].join("|");
        })();
      </script>`,
      "#pdoc-out",
    );
    assert.equal(
      parentDocRes.text,
      "true|true|PDOC_OK|楼层正文|true|SYM_OK|rgb(1, 2, 3)|true|0|true|true|true",
      `Virtual parent document shim + #264 fixes must pass end-to-end, got: ${parentDocRes.text}`,
    );
    assert.deepEqual(
      parentDocRes.diagnostics?.scriptErrors ?? [],
      [],
      `Virtual parent document scenario must produce 0 scriptErrors, got: ${JSON.stringify(parentDocRes.diagnostics)}`,
    );

    // Scenario O (Bundle Y): Playwright verification for window.builtin.duringGenerating(),
    // window.tailwind guard, --mainFontSize token, #elaina-sandbox-root `display: flow-root`
    // zero margin-collapse bottom clip, and off-canvas drawer `overflow-x: clip` (no ghost scrollbar).
    const bundleYRes = await page.evaluate(
      ({ baseUrl: b, seed: s }) => {
        return new Promise((resolveScenario, rejectScenario) => {
          const timeout = setTimeout(() => rejectScenario(new Error("Timeout waiting for Scenario O")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.style.width = "100%";
          iframe.style.height = "400px";
          const id = "sc_bundle_y_fixes";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          const cardHtml = `
            <style>
              body { overflow-x: hidden; }
              .y-card { margin-top: 14px; margin-bottom: 18px; height: 220px; position: relative; font-size: var(--mainFontSize); }
              .y-offscreen-drawer { position: absolute; left: calc(100% + 20px); top: 0; width: 240px; height: 80px; }
            </style>
            <script src="https://cdn.tailwindcss.com"></script>
            <div class="y-card" id="y-card">
              <div id="y-out"></div>
              <div class="y-offscreen-drawer">Hidden Drawer</div>
            </div>
            <script>
              tailwind.config = { darkMode: "class" };
              window.__yBefore = window.builtin.duringGenerating();
              window.__yHasTailwind = typeof window.tailwind === "object" && window.tailwind !== null && window.tailwind.config?.darkMode === "class";
              window.__yMainFont = getComputedStyle(document.documentElement).getPropertyValue("--mainFontSize").trim();
              window.__yStates = [window.__yBefore];
              TavernHelper.eventOn(window.tavern_events.GENERATION_STARTED, () => {
                window.__yStates.push(window.builtin.duringGenerating());
              });
              TavernHelper.eventOn(window.tavern_events.GENERATION_ENDED, () => {
                window.__yStates.push(window.builtin.duringGenerating());
                document.getElementById("y-out").textContent = [
                  window.__yStates.join(","),
                  window.__yHasTailwind,
                  window.__yMainFont,
                ].join("|");
              });
            </script>
          `;

          let lastHeight = 0;
          let lastDiagnostics = null;
          let eventsSent = false;

          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: cardHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                b,
              );
            } else if (d.type === "elaina_iframe_height") {
              lastHeight = d.height;
            } else if (d.type === "elaina_sandbox_diagnostics") {
              lastDiagnostics = d.diagnostics;
              if (!eventsSent) {
                eventsSent = true;
                iframe.contentWindow.postMessage(
                  {
                    channel: "elaina_sandbox_v1",
                    instanceId: id,
                    type: "elaina_sandbox_host_event",
                    eventName: "generation_started",
                    payload: {},
                  },
                  b,
                );
                setTimeout(() => {
                  iframe.contentWindow.postMessage(
                    {
                      channel: "elaina_sandbox_v1",
                      instanceId: id,
                      type: "elaina_sandbox_host_event",
                      eventName: "generation_ended",
                      payload: {},
                    },
                    b,
                  );
                }, 40);
              }
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);

          const poll = setInterval(() => {
            try {
              const doc = iframe.contentDocument;
              const out = doc?.getElementById("y-out");
              if (out && out.textContent && lastHeight > 0 && lastDiagnostics) {
                const root = doc.getElementById("elaina-sandbox-root");
                const card = doc.getElementById("y-card");
                const rootStyle = iframe.contentWindow.getComputedStyle(root);
                const cardRect = card.getBoundingClientRect();
                const rootRect = root.getBoundingClientRect();
                clearInterval(poll);
                clearTimeout(timeout);
                window.removeEventListener("message", onMsg);
                resolveScenario({
                  text: out.textContent.trim(),
                  lastHeight,
                  rootDisplay: rootStyle.display,
                  rootOverflowX: root.style.overflowX || rootStyle.overflowX,
                  rootTop: Math.round(rootRect.top),
                  cardBottom: Math.round(cardRect.bottom),
                  docOverflowX: doc.documentElement.scrollWidth - doc.documentElement.clientWidth,
                  diagnostics: lastDiagnostics,
                });
              }
            } catch {
              // wait
            }
          }, 35);
        });
      },
      { baseUrl, seed },
    );
    assert.equal(
      bundleYRes.text,
      "false,true,false|true|15px",
      `Bundle Y runtime must track builtin.duringGenerating() transitions, window.tailwind guard, and --mainFontSize, got: ${JSON.stringify(bundleYRes)}`,
    );
    assert.equal(
      bundleYRes.rootDisplay,
      "flow-root",
      `#elaina-sandbox-root must compute display: flow-root, got: ${bundleYRes.rootDisplay}`,
    );
    assert.equal(
      bundleYRes.rootTop,
      0,
      `#elaina-sandbox-root flow-root BFC must prevent top margin collapse (rootTop === 0), got: ${bundleYRes.rootTop}`,
    );
    assert.ok(
      bundleYRes.lastHeight >= bundleYRes.cardBottom,
      `Reported iframe height (${bundleYRes.lastHeight}) must cover full card bottom (${bundleYRes.cardBottom}) with zero margin-collapse clip`,
    );
    assert.equal(
      bundleYRes.rootOverflowX,
      "clip",
      `Off-canvas drawer under body { overflow-x: hidden } must set overflow-x: clip (no ghost scrollbar), got: ${JSON.stringify(bundleYRes)}`,
    );
    assert.ok(
      bundleYRes.docOverflowX <= 1,
      `Off-canvas drawer must not introduce horizontal document overflow, got: ${bundleYRes.docOverflowX}`,
    );
    assert.deepEqual(
      bundleYRes.diagnostics?.scriptErrors ?? [],
      [],
      `Bundle Y Scenario O must produce 0 scriptErrors, got: ${JSON.stringify(bundleYRes.diagnostics)}`,
    );

    // Scenario P (Bundle V): Desktop Playwright checks for:
    //   P1. Compact ~360px status iframe fixed-modal (.gf-modal + .gf-win 640px) auto-expand & restore with zero clipping
    //   P2. Session script host (#elaina-script-host-slot) <style> harvest + #chat > .mes > .mes_text fragment hydration
    //   P3. Centered narrow 860px card contentInsetRight > 0 reporting on wider viewport
    const bundleVContext = await browser.newContext({ viewport: { width: 1200, height: 844 } });
    const bundleVPage = await bundleVContext.newPage();
    await bundleVPage.goto(`${baseUrl}/harness.html`);

    // P1: Compact status card fixed-modal auto-expand & clean shrink-back
    const p1Setup = await bundleVPage.evaluate(
      ({ baseUrl: b, seed: s }) => {
        return new Promise((resolveP1, rejectP1) => {
          const timeout = setTimeout(() => rejectP1(new Error("Timeout waiting for Bundle V P1 setup")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.id = "bundle-v-p1-frame";
          iframe.style.width = "100%";
          iframe.style.height = "360px";
          iframe.style.border = "0";
          const id = "sc_bundle_v_p1_modal";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          const cardHtml = `
            <style>
              .gf-status-card { height: 360px; background: #181a22; color: #f3ede0; padding: 16px; box-sizing: border-box; }
              .gf-modal {
                position: fixed;
                inset: 0;
                display: none;
                align-items: center;
                justify-content: center;
                background: rgba(0, 0, 0, 0.72);
                padding: 16px;
                box-sizing: border-box;
                z-index: 999;
              }
              .gf-modal.open { display: flex; }
              .gf-win {
                width: 480px;
                max-height: 86vh;
                height: 640px;
                background: #232634;
                border-radius: 12px;
                padding: 18px;
                box-sizing: border-box;
                display: flex;
                flex-direction: column;
                justify-content: space-between;
              }
            </style>
            <div class="gf-status-card">
              <div>紧凑状态卡 (360px)</div>
              <button id="open-gf-modal" type="button">打开详细档案</button>
            </div>
            <div id="gf-modal" class="gf-modal">
              <div id="gf-win" class="gf-win">
                <div id="gf-win-head">角色详细档案</div>
                <div style="flex:1;overflow:auto;">档案主体内容</div>
                <button id="close-gf-modal" type="button">关闭弹窗</button>
              </div>
            </div>
            <script>
              const modal = document.getElementById("gf-modal");
              document.getElementById("open-gf-modal").addEventListener("click", () => {
                modal.classList.add("open");
              });
              document.getElementById("close-gf-modal").addEventListener("click", () => {
                modal.classList.remove("open");
              });
            </script>
          `;

          const heights = [];
          let lastHeight = 0;
          let mounted = false;

          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: cardHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                b,
              );
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_visible_viewport",
                  top: 0,
                  height: 760,
                  stageHeight: 760,
                },
                b,
              );
            } else if (d.type === "elaina_iframe_height") {
              lastHeight = d.height;
              heights.push(d.height);
              iframe.style.height = `${d.height}px`;
            } else if (d.type === "elaina_sandbox_scripts_ready") {
              mounted = true;
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);

          window.__bundleVP1 = {
            get lastHeight() {
              return lastHeight;
            },
            get heights() {
              return [...heights];
            },
            measureWin() {
              const doc = iframe.contentDocument;
              const win = doc?.getElementById("gf-win");
              if (!win) return null;
              const r = win.getBoundingClientRect();
              return {
                top: Math.round(r.top),
                bottom: Math.round(r.bottom),
                height: Math.round(r.height),
                iframeHeight: iframe.clientHeight,
              };
            },
            cleanup() {
              clearTimeout(timeout);
              window.removeEventListener("message", onMsg);
            },
          };

          const poll = setInterval(() => {
            if (mounted && lastHeight >= 340 && lastHeight <= 420) {
              clearInterval(poll);
              clearTimeout(timeout);
              resolveP1({ initialHeight: lastHeight });
            }
          }, 35);
        });
      },
      { baseUrl, seed },
    );
    assert.ok(
      p1Setup.initialHeight >= 340 && p1Setup.initialHeight <= 420,
      `Compact status card initial height must settle near 360px, got ${p1Setup.initialHeight}`,
    );

    const p1Frame = bundleVPage.frameLocator("#bundle-v-p1-frame");
    await p1Frame.locator("#open-gf-modal").click();
    await bundleVPage.waitForFunction(
      () => window.__bundleVP1.lastHeight >= 600,
      null,
      { timeout: 5000 },
    );
    await bundleVPage.waitForTimeout(120);
    const p1Expanded = await bundleVPage.evaluate(() => ({
      expandedHeight: window.__bundleVP1.lastHeight,
      winRect: window.__bundleVP1.measureWin(),
    }));
    assert.ok(
      p1Expanded.expandedHeight > 360 && p1Expanded.expandedHeight >= 600,
      `Compact status iframe must auto-expand cleanly above 360px when fixed modal opens, got: ${JSON.stringify(p1Expanded)}`,
    );
    assert.ok(
      p1Expanded.winRect &&
        p1Expanded.winRect.top >= 0 &&
        p1Expanded.winRect.bottom <= p1Expanded.winRect.iframeHeight + 2 &&
        p1Expanded.winRect.height >= 500,
      `Opened fixed modal .gf-win must render with zero top/bottom clipping, got: ${JSON.stringify(p1Expanded)}`,
    );

    await p1Frame.locator("#close-gf-modal").click();
    await bundleVPage.waitForFunction(
      (initH) => {
        const attr = document
          .getElementById("bundle-v-p1-frame")
          ?.contentDocument?.getElementById("gf-modal")
          ?.getAttribute("data-elaina-pinned-overlay");
        return Math.abs(window.__bundleVP1.lastHeight - initH) <= 12 && attr === null;
      },
      p1Setup.initialHeight,
      { timeout: 5000 },
    );
    const p1Restored = await bundleVPage.evaluate(() => {
      const h = window.__bundleVP1.lastHeight;
      const modalAttr = document
        .getElementById("bundle-v-p1-frame")
        ?.contentDocument?.getElementById("gf-modal")
        ?.getAttribute("data-elaina-pinned-overlay");
      window.__bundleVP1.cleanup();
      return { height: h, modalAttr };
    });
    assert.ok(
      Math.abs(p1Restored.height - p1Setup.initialHeight) <= 12,
      `Compact status iframe must shrink back to ~${p1Setup.initialHeight}px on modal close, got ${p1Restored.height}`,
    );
    assert.equal(
      p1Restored.modalAttr,
      null,
      `Closed .gf-modal must unpin and clear data-elaina-pinned-overlay, got ${p1Restored.modalAttr}`,
    );

    // P2: Session script host (#elaina-script-host-slot) <style> harvest & #chat > .mes > .mes_text hydration
    const p2Res = await bundleVPage.evaluate(
      ({ baseUrl: b, seed: s }) => {
        return new Promise((resolveP2, rejectP2) => {
          const timeout = setTimeout(() => rejectP2(new Error("Timeout waiting for Bundle V P2 hydration")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.style.width = "100%";
          iframe.style.height = "120px";
          const id = "sc_bundle_v_p2_session_host";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          const fakeWebpDataUri = "data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=";
          const hostHtml = `
            <div id="elaina-script-host-slot"></div>
            <script>
              const st = document.createElement("style");
              st.id = "gf-session-ava-style";
              st.textContent = ".gf-ava-badge { border-radius: 9999px; border: 2px solid #c5a265; }";
              document.head.appendChild(st);

              const hydrateImgs = (root) => {
                if (!root || !root.querySelectorAll) return;
                root.querySelectorAll('img[data-gf-ava="凯特|惊讶"]').forEach((img) => {
                  img.setAttribute("src", "${fakeWebpDataUri}");
                  img.setAttribute("data-gf-hydrated", "1");
                });
              };
              const chat = document.getElementById("chat");
              if (chat) {
                hydrateImgs(chat);
                const mo = new MutationObserver(() => hydrateImgs(chat));
                mo.observe(chat, { childList: true, subtree: true });
              }
            </script>
          `;

          let harvestedStyles = [];
          let hydrateResponse = null;
          let hydrateSent = false;

          const finishIfReady = () => {
            if (harvestedStyles.length > 0 && hydrateResponse) {
              clearTimeout(timeout);
              window.removeEventListener("message", onMsg);
              resolveP2({ harvestedStyles, hydrateResponse, expectedDataUri: fakeWebpDataUri });
            }
          };

          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: hostHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                b,
              );
            } else if (d.type === "elaina_session_injected_styles") {
              harvestedStyles = Array.isArray(d.styles) ? d.styles : [];
              finishIfReady();
            } else if (d.type === "elaina_sandbox_scripts_ready" && !hydrateSent) {
              hydrateSent = true;
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_session_hydrate_request",
                  requestId: "req_p2_kate_1",
                  messageId: 1,
                  fragments: {
                    frag_kate: '<div class="gf-ava-badge"><img data-gf-ava="凯特|惊讶" alt="凯特"></div>',
                  },
                },
                b,
              );
            } else if (d.type === "elaina_session_hydrate_response" && d.requestId === "req_p2_kate_1") {
              hydrateResponse = d;
              finishIfReady();
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);
        });
      },
      { baseUrl, seed },
    );
    assert.ok(
      p2Res.harvestedStyles.some((css) => css.includes(".gf-ava-badge")),
      `elaina_session_injected_styles must harvest dynamically injected <style>, got: ${JSON.stringify(p2Res.harvestedStyles)}`,
    );
    assert.ok(
      String(p2Res.hydrateResponse?.fragments?.frag_kate ?? "").includes(`src="${p2Res.expectedDataUri}"`),
      `elaina_session_hydrate_response must return hydrated data:image/webp src, got: ${JSON.stringify(p2Res.hydrateResponse)}`,
    );

    // P3: Centered narrow 860px card contentInsetRight > 0 in wider 1200px viewport
    const p3Res = await bundleVPage.evaluate(
      ({ baseUrl: b, seed: s }) => {
        return new Promise((resolveP3, rejectP3) => {
          const timeout = setTimeout(() => rejectP3(new Error("Timeout waiting for Bundle V P3 contentInsetRight")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.style.width = "100%";
          iframe.style.height = "320px";
          iframe.style.border = "0";
          const id = "sc_bundle_v_p3_inset";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          const cardHtml = `
            <div style="width: 860px; margin: 0 auto; height: 280px; background: #1e212b; color: #f5efe4; border-radius: 12px; padding: 16px; box-sizing: border-box;">
              860px Centered Status Card
            </div>
          `;

          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: cardHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                b,
              );
            } else if (d.type === "elaina_iframe_height" && typeof d.contentInsetRight === "number" && d.contentInsetRight > 0) {
              clearTimeout(timeout);
              window.removeEventListener("message", onMsg);
              resolveP3({ height: d.height, contentInsetRight: d.contentInsetRight });
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);
        });
      },
      { baseUrl, seed },
    );
    assert.ok(
      p3Res.contentInsetRight >= 140 && p3Res.contentInsetRight <= 200,
      `Centered 860px card in 1200px viewport must report contentInsetRight ~170px (> 0), got: ${JSON.stringify(p3Res)}`,
    );

    await bundleVContext.close();

    // Scenario M2 (#226 + Android Remote PC TTS): `390x844` `?mobile=1` Direct Mount, Onboarding Banner,
    // Zero Overflow, Unpaired/Offline Hidden TTS -> Sync Pairing -> Paired/Online PC TTS Activation
    const mobileContext = await browser.newContext({ viewport: { width: 390, height: 844 } });
    const mobilePage = await mobileContext.newPage();
    const mobilePageErrors = [];
    mobilePage.on("pageerror", (err) => mobilePageErrors.push(String(err)));
    await mobilePage.addInitScript(() => {
      const mobileCard = {
        id: "companion.elaina",
        name: "星轨旅人 · 妮可",
        description: "移动端冒烟测试卡",
        firstMessage: "夜色笼罩着古老的钟楼，微风吹动了旅人的斗篷。\n「今晚的星轨格外清晰，我们出发吧？」",
        alternateGreetings: [],
        avatarPath: null,
        tags: ["mobile"],
        lorebook: [],
        regexScripts: [],
        tavernHelperScripts: [],
      };
      const syncedPcCard = {
        ...mobileCard,
        id: "card_mobile_rose",
        name: "玫瑰回廊 · PC同步卡",
      };
      const mobileTurn = {
        id: "m_turn_1",
        role: "stage",
        createdAt: "2026-12-26T00:00:00Z",
        rawOutput: mobileCard.firstMessage,
        beats: [
          {
            sequence: 1,
            speakerId: "narrator",
            speakerName: "旁白",
            emotion: "neutral",
            displayText: mobileCard.firstMessage,
            speechText: "",
            pauseAfterMs: 0,
          },
        ],
      };
      const mobileSession = {
        id: "sess_mobile_1",
        cardId: mobileCard.id,
        title: "钟楼初遇",
        createdAt: "2026-12-26T00:00:00Z",
        updatedAt: "2026-12-26T00:00:00Z",
        turns: [mobileTurn],
        storyNodes: [
          {
            id: mobileTurn.id,
            parentId: null,
            userInput: null,
            stageTurn: mobileTurn,
            createdAt: mobileTurn.createdAt,
          },
        ],
        activeLeafId: mobileTurn.id,
        variables: {},
      };
      const mobileSyncState = {
        ok: true,
        deviceId: "dev_android_phone",
        config: {
          lanEnabled: false,
          lanPort: 17865,
          lanPeerUrl: "",
          lanPeerToken: "",
          webdavUrl: "https://dav.jianguoyun.com/dav/",
          webdavUsername: "",
          webdavPasswordSet: false,
          webdavAutoSync: false,
          includeAvatars: true,
          includeApiKeys: false,
        },
        lanServer: null,
        localCounts: { cards: 1, sessions: 1, presets: 0, worldbooks: 0 },
      };
      let lastSyncPayload = null;
      let mobilePairedOnline = false;
      window.__mobileSyncLastPayload = () => lastSyncPayload;
      window.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { label: "main", windowLabel: "main" },
        },
        convertFileSrc: (p) => String(p || ""),
        transformCallback: () => 1,
        invoke: async (cmd, args = {}) => {
          if (cmd === "get_my_label") return "main";
          if (cmd === "plugin:window|is_maximized") return true;
          if (cmd.startsWith("plugin:event|")) return 1;
          if (cmd !== "dispatch_app_command") return null;
          const envelope = args.command || {};
          const kind = envelope.kind;
          const payload = envelope.payload || {};
          const ok = (data) => ({
            protocol_version: "elaina.backend.v1.0",
            command_id: envelope.id || "mock_mobile_cmd",
            ok: true,
            status: "completed",
            payload: data,
            timestamp: new Date().toISOString(),
          });
          if (kind === "settings_read") {
            if (payload.scope === "runtime_config") {
              return ok({
                reason_primary: { provider: "openai", model: "claude-sonnet-4" },
                providers: {},
              });
            }
            if (payload.scope === "model_catalog") {
              return ok({ version: 1, providers: {} });
            }
            if (payload.scope === "theater_state") {
              return ok({
                activeSessionId: mobileSession.id,
                cards: mobilePairedOnline ? [mobileCard, syncedPcCard] : [mobileCard],
                sessions: [
                  {
                    id: mobileSession.id,
                    cardId: mobileCard.id,
                    title: mobileSession.title,
                    createdAt: mobileSession.createdAt,
                    updatedAt: mobileSession.updatedAt,
                    turnCount: 1,
                  },
                ],
                presets: [],
                worldbooks: [],
                regexScripts: [],
                personas: [],
                modelProfiles: [],
                cardRenderModePrefs: {},
                globalVars: {},
              });
            }
            if (payload.scope === "theater_session") {
              return ok(mobileSession);
            }
            if (payload.scope === "theater_card") {
              return ok({
                ok: true,
                card: payload.cardId === syncedPcCard.id ? syncedPcCard : mobileCard,
              });
            }
            if (payload.scope === "theater_card_gallery_files") {
              return ok({
                cardId: mobileCard.id,
                defaultDir: "",
                effectiveDir: "",
                exists: false,
                files: [],
              });
            }
            if (payload.scope === "theater_sync_status") {
              return ok(mobileSyncState);
            }
            if (payload.scope === "theater_sync_ping") {
              if (mobilePairedOnline) {
                return ok({
                  ok: true,
                  online: true,
                  paired: true,
                  remoteTts: true,
                  deviceName: "Test-PC",
                });
              }
              return ok({
                ok: true,
                online: false,
                paired: false,
                remoteTts: false,
              });
            }
            return ok({});
          }
          if (kind === "settings_write") {
            if (payload.action === "theater_sync_config") {
              mobileSyncState.config = { ...mobileSyncState.config, ...payload };
              return ok(mobileSyncState);
            }
            if (payload.action === "theater_sync_now") {
              lastSyncPayload = payload;
              mobilePairedOnline = true;
              return ok({
                ok: true,
                target: payload.target === "webdav" ? "webdav" : "lan",
                pulledCards: 2,
                pushedCards: 1,
                pulledAvatars: 2,
                mergedSessions: 3,
                preservedBranches: 1,
                syncedConfigBundle: true,
                syncedAt: new Date().toISOString(),
                message: "移动端双向同步完成",
              });
            }
            return ok({ ok: true });
          }
          return ok({});
        },
      };
    });

    await mobilePage.goto(`${baseUrl}/index.html?mobile=1`, { waitUntil: "networkidle" });
    await mobilePage.locator('[data-theater-mobile-root="1"]').waitFor({ state: "visible", timeout: 10000 });
    await mobilePage
      .locator('.theater-stage-root[data-mobile-runtime="1"]')
      .waitFor({ state: "visible", timeout: 10000 });
    await mobilePage.getByText("夜色笼罩着古老的钟楼").waitFor({ state: "visible", timeout: 10000 });

    const mobileLayoutAudit = await mobilePage.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
      onboardingBannerCount: document.querySelectorAll('[data-testid="mobile-onboarding-banner"]').length,
      chapterReadBtnCount: document.querySelectorAll('[data-testid="chapter-read-btn"]').length,
      readerBarCount: document.querySelectorAll('[data-testid="theater-reader-bar"]').length,
      winChromeCount: document.querySelectorAll(
        'button[aria-label="最小化妮可冒险谭"], button[aria-label="最大化妮可冒险谭窗口"], button[aria-label="还原妮可冒险谭窗口"], button[aria-label="关闭妮可冒险谭"]',
      ).length,
      leftFolioCount: document.querySelectorAll(".theater-folio-left").length,
    }));
    assert.ok(
      mobileLayoutAudit.scrollWidth <= mobileLayoutAudit.innerWidth,
      `Mobile 390x844 must have 0 horizontal overflow, got: ${JSON.stringify(mobileLayoutAudit)}`,
    );
    assert.equal(
      mobileLayoutAudit.onboardingBannerCount,
      1,
      `Unpaired fresh mobile runtime must show mobile-onboarding-banner, got: ${JSON.stringify(mobileLayoutAudit)}`,
    );
    assert.equal(
      mobileLayoutAudit.chapterReadBtnCount,
      0,
      `Unpaired/offline mobile runtime must hide TTS 朗读 button, got: ${JSON.stringify(mobileLayoutAudit)}`,
    );
    assert.equal(
      mobileLayoutAudit.readerBarCount,
      0,
      `Mobile runtime must not render TheaterReaderBar, got: ${JSON.stringify(mobileLayoutAudit)}`,
    );
    assert.equal(
      mobileLayoutAudit.winChromeCount,
      0,
      `Mobile runtime must hide desktop -/□/× window chrome, got: ${JSON.stringify(mobileLayoutAudit)}`,
    );
    assert.equal(
      mobileLayoutAudit.leftFolioCount,
      0,
      `Mobile 390x844 must collapse left folio column, got: ${JSON.stringify(mobileLayoutAudit)}`,
    );

    // Verify compact mobile menu sheet opens and stays within 390px viewport
    await mobilePage.locator('[data-testid="mobile-menu-btn"]').click();
    await mobilePage.locator('[data-testid="mobile-menu-sheet"]').waitFor({ state: "visible", timeout: 5000 });
    const overflowWithMenu = await mobilePage.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    );
    assert.equal(overflowWithMenu, true, "Mobile menu sheet must not cause horizontal overflow");
    await mobilePage.locator('[data-testid="mobile-menu-btn"]').click();
    await mobilePage.locator('[data-testid="mobile-menu-sheet"]').waitFor({ state: "hidden", timeout: 5000 });

    // Open TheaterSyncModal on mobile, paste elaina-sync:// pairing URI, verify auto-fill & sync report
    await mobilePage.locator('[data-testid="topbar-sync-btn"]').click();
    const mobileSyncModal = mobilePage.locator('[data-testid="theater-sync-modal"]');
    await mobileSyncModal.waitFor({ state: "visible", timeout: 5000 });
    await mobileSyncModal
      .locator('input[aria-label="粘贴配对码"]')
      .fill("elaina-sync://pair?url=http%3A%2F%2F192.168.1.50%3A17865&token=abcdef0123456789");
    assert.equal(
      await mobileSyncModal.locator('input[aria-label="同步服务地址"]').inputValue(),
      "http://192.168.1.50:17865",
      "Pasting elaina-sync:// URI must auto-fill LAN URL",
    );
    assert.equal(
      await mobileSyncModal.locator('input[aria-label="配对密钥"]').inputValue(),
      "abcdef0123456789",
      "Pasting elaina-sync:// URI must auto-fill pairing token",
    );
    await mobileSyncModal.locator('button:has-text("立即双向同步")').click();
    const mobileMergeReport = mobileSyncModal.locator('[data-testid="sync-merge-report"]');
    await mobileMergeReport.waitFor({ state: "visible", timeout: 5000 });
    const mobileMergeText = await mobileMergeReport.innerText();
    assert.ok(
      mobileMergeText.includes("合并存档：3") && mobileMergeText.includes("保留双端分支：1"),
      `Mobile LAN sync report must display mergedSessions & preservedBranches, got: ${mobileMergeText}`,
    );
    const mobileOverflowWithModal = await mobilePage.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    );
    assert.equal(mobileOverflowWithModal, true, "TheaterSyncModal on 390x844 must not overflow horizontally");

    // Close sync modal via post-sync CTA and verify PC online status dot + remote-backed TTS activate
    await mobileSyncModal.locator('[data-testid="sync-enter-theater-btn"]').click();
    await mobileSyncModal.waitFor({ state: "hidden", timeout: 5000 });
    await mobilePage.locator('[data-testid="topbar-pc-status-dot"]').waitFor({ state: "visible", timeout: 5000 });
    await mobilePage.locator('[data-testid="chapter-read-btn"]').first().waitFor({ state: "visible", timeout: 5000 });
    const mobilePostSyncAudit = await mobilePage.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
      onboardingBannerCount: document.querySelectorAll('[data-testid="mobile-onboarding-banner"]').length,
      pcStatusDotCount: document.querySelectorAll('[data-testid="topbar-pc-status-dot"]').length,
      chapterReadBtnCount: document.querySelectorAll('[data-testid="chapter-read-btn"]').length,
    }));
    assert.ok(
      mobilePostSyncAudit.scrollWidth <= mobilePostSyncAudit.innerWidth,
      `Mobile 390x844 post-sync with PC TTS enabled must have 0 horizontal overflow, got: ${JSON.stringify(mobilePostSyncAudit)}`,
    );
    assert.equal(
      mobilePostSyncAudit.onboardingBannerCount,
      0,
      `Post-sync paired mobile runtime must hide mobile-onboarding-banner, got: ${JSON.stringify(mobilePostSyncAudit)}`,
    );
    assert.ok(
      mobilePostSyncAudit.pcStatusDotCount >= 1 && mobilePostSyncAudit.chapterReadBtnCount >= 1,
      `Paired online mobile runtime must surface topbar-pc-status-dot and chapter-read-btn, got: ${JSON.stringify(mobilePostSyncAudit)}`,
    );
    assert.deepEqual(
      mobilePageErrors,
      [],
      `Mobile 390x844 runtime must produce 0 uncaught pageerror exceptions, got: ${mobilePageErrors.join("; ")}`,
    );
    await mobileContext.close();

    // Scenario Q (Bundle G): Zod v4 .loose(), MO=false render-event hydration + adaptive settle,
    // Bridge parity (0 missingApis), and buildHostMountSlotWidgetHtml interactive stub slot mount.
    const scenarioQTempDir = mkdtempSync(join(tmpdir(), "elaina-bundle-g-q-"));
    let hostMountSlotHtml = "";
    try {
      writeFileSync(
        join(scenarioQTempDir, "react.mjs"),
        "export const memo = (c) => c; export const useCallback = (f) => f; export const useEffect = () => {}; export const useMemo = (f) => f(); export const useRef = (v) => ({ current: v }); export const useState = (v) => [v, () => {}]; export default { memo, useCallback, useEffect, useMemo, useRef, useState };\n",
        "utf8",
      );
      writeFileSync(
        join(scenarioQTempDir, "react-dom.mjs"),
        "export const createPortal = (children) => children ?? null; export default { createPortal };\n",
        "utf8",
      );
      writeFileSync(
        join(scenarioQTempDir, "theaterBridgeHost.mjs"),
        "export function broadcastTheaterHostEvent() {}\nexport function subscribeTheaterHostEvents() { return () => {}; }\n",
        "utf8",
      );
      writeFileSync(
        join(scenarioQTempDir, "TheaterHtmlWidget.mjs"),
        "export function TheaterHtmlWidget() { return null; }\n",
        "utf8",
      );
      writeFileSync(
        join(scenarioQTempDir, "theaterPortal.mjs"),
        'export const THEATER_PORTAL_ROOT_ATTR = "data-theater-portal-root";\nexport function getTheaterPortalContainer() { return null; }\n',
        "utf8",
      );
      transpileTsFile(
        join(webRoot, "src", "UI", "Theater", "renderers", "theaterDisplayRegex.ts"),
        join(scenarioQTempDir, "theaterDisplayRegex.mjs"),
      );
      let sessionHostCode = ts.transpileModule(
        readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterSessionScriptHost.tsx"), "utf8"),
        {
          compilerOptions: {
            module: ts.ModuleKind.ES2022,
            target: ts.ScriptTarget.ES2022,
            jsx: ts.JsxEmit.React,
            importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
          },
        },
      ).outputText;
      sessionHostCode = sessionHostCode
        .replaceAll('from "react"', 'from "./react.mjs"')
        .replaceAll('from "react-dom"', 'from "./react-dom.mjs"')
        .replaceAll('from "../../Service/theaterBridgeHost"', 'from "./theaterBridgeHost.mjs"')
        .replaceAll('from "./TheaterHtmlWidget"', 'from "./TheaterHtmlWidget.mjs"')
        .replaceAll('from "./theaterPortal"', 'from "./theaterPortal.mjs"');
      writeFileSync(join(scenarioQTempDir, "TheaterSessionScriptHost.mjs"), sessionHostCode, "utf8");
      let hostMountRouterCode = ts.transpileModule(
        readFileSync(join(webRoot, "src", "UI", "Theater", "renderers", "hostMountRouter.ts"), "utf8"),
        {
          compilerOptions: {
            module: ts.ModuleKind.ES2022,
            target: ts.ScriptTarget.ES2022,
            importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
          },
        },
      ).outputText;
      hostMountRouterCode = hostMountRouterCode
        .replaceAll('from "../TheaterSessionScriptHost"', 'from "./TheaterSessionScriptHost.mjs"')
        .replaceAll('from "./theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"');
      writeFileSync(join(scenarioQTempDir, "hostMountRouter.mjs"), hostMountRouterCode, "utf8");
      const hostMountRouterMod = await import(
        `${pathToFileURL(join(scenarioQTempDir, "hostMountRouter.mjs")).href}?t=${Date.now()}`
      );
      hostMountSlotHtml = hostMountRouterMod.buildHostMountSlotWidgetHtml(
        '<span class="q3-slot-stub" data-q3-interactive-slot="1"></span>',
        [
          {
            id: "th_q3_interactive",
            name: "Q3互动槽位引擎",
            enabled: true,
            content: `
              const mountSlot = () => {
                const slot = document.querySelector('[data-q3-interactive-slot="1"]');
                if (!slot || slot.getAttribute('data-q3-mounted') === '1') return;
                slot.setAttribute('data-q3-mounted', '1');
                slot.innerHTML = '<div class="q3-card"><button id="q3-action-btn" type="button">触发互动</button><span id="q3-count">0</span></div>';
                const btn = slot.querySelector('#q3-action-btn');
                const cnt = slot.querySelector('#q3-count');
                let clicks = 0;
                btn.addEventListener('click', () => {
                  clicks += 1;
                  cnt.textContent = String(clicks);
                  btn.setAttribute('data-clicked', '1');
                });
              };
              mountSlot();
              eventOn(tavern_events.CHARACTER_MESSAGE_RENDERED, mountSlot);
            `,
          },
        ],
        { messageId: 2, title: "Q3互动槽位引擎" },
      );
    } finally {
      rmSync(scenarioQTempDir, { recursive: true, force: true });
    }

    const bundleGContext = await browser.newContext({ viewport: { width: 1200, height: 800 } });
    const bundleGPage = await bundleGContext.newPage();
    await bundleGPage.goto(`${baseUrl}/harness.html`);

    // Q1: Zod v4 `.loose()` + Bridge Parity (0 missingApis, 0 scriptErrors)
    const q1Res = await bundleGPage.evaluate(
      ({ baseUrl: b, seed: s }) => {
        return new Promise((resolveQ1, rejectQ1) => {
          const timeout = setTimeout(() => rejectQ1(new Error("Timeout waiting for Bundle G Q1")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.style.width = "100%";
          iframe.style.height = "200px";
          const id = "sc_bundle_g_q1_zod_bridge";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          const q1Html = `
            <div id="q1-out"></div>
            <script>
              (async () => {
                const parsed = z.object({ a: z.string() }).loose().parse({ a: "hello", extraNum: 42, extraFlag: true });
                const mvuBefore = Mvu.getVariables();
                await TavernHelper.Mvu.setMvuData({ stat_data: { hp: 99, location: "星港" } });
                TavernHelper.setExtensionPrompt("q1_prompt", "Bundle G prompt test", 1, 0);
                const mvuAfter = Mvu.getVariables();
                const out = {
                  parsedA: parsed.a,
                  extraNum: parsed.extraNum,
                  extraFlag: parsed.extraFlag,
                  hasSetMvuData: typeof TavernHelper.Mvu.setMvuData === "function",
                  hasMvuGetVariables: typeof Mvu.getVariables === "function",
                  hasSetExtensionPrompt: typeof TavernHelper.setExtensionPrompt === "function",
                  hasThSillyTavern: Boolean(TavernHelper.SillyTavern && typeof TavernHelper.SillyTavern.getContext === "function"),
                  hasStTavernHelper: Boolean(SillyTavern.TavernHelper && typeof SillyTavern.TavernHelper.getVariables === "function"),
                  userMsgRendered: tavern_events.USER_MESSAGE_RENDERED,
                  beforeHp: mvuBefore && mvuBefore.stat_data ? mvuBefore.stat_data.hp : null,
                  afterHp: mvuAfter && mvuAfter.stat_data ? mvuAfter.stat_data.hp : null,
                };
                document.getElementById("q1-out").textContent = JSON.stringify(out);
              })();
            </script>
          `;

          let lastDiagnostics = null;
          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: q1Html,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                b,
              );
            } else if (d.type === "elaina_sandbox_diagnostics") {
              lastDiagnostics = d.diagnostics;
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);

          const poll = setInterval(() => {
            try {
              const txt = iframe.contentDocument?.getElementById("q1-out")?.textContent?.trim() || "";
              if (txt && lastDiagnostics) {
                clearInterval(poll);
                clearTimeout(timeout);
                window.removeEventListener("message", onMsg);
                resolveQ1({ payload: JSON.parse(txt), diagnostics: lastDiagnostics });
              }
            } catch {
              // ignore cross-tick
            }
          }, 35);
        });
      },
      { baseUrl, seed },
    );
    assert.equal(q1Res.payload.parsedA, "hello", "Zod v4 .loose() must preserve declared field");
    assert.equal(q1Res.payload.extraNum, 42, "Zod v4 .loose() must pass extra numeric key");
    assert.equal(q1Res.payload.extraFlag, true, "Zod v4 .loose() must pass extra boolean key");
    assert.equal(q1Res.payload.hasSetMvuData, true, "TavernHelper.Mvu.setMvuData must be a function");
    assert.equal(q1Res.payload.hasMvuGetVariables, true, "Mvu.getVariables must be a function");
    assert.equal(q1Res.payload.hasSetExtensionPrompt, true, "TavernHelper.setExtensionPrompt must be a function");
    assert.equal(q1Res.payload.hasThSillyTavern, true, "TavernHelper.SillyTavern must be exposed");
    assert.equal(q1Res.payload.hasStTavernHelper, true, "SillyTavern.TavernHelper must be exposed");
    assert.equal(q1Res.payload.userMsgRendered, "user_message_rendered", "tavern_events.USER_MESSAGE_RENDERED must match");
    assert.equal(q1Res.payload.afterHp, 99, "TavernHelper.Mvu.setMvuData must update Mvu.getVariables() state");
    assert.deepEqual(
      q1Res.diagnostics.scriptErrors,
      [],
      `Scenario Q1 must have 0 scriptErrors, got: ${JSON.stringify(q1Res.diagnostics.scriptErrors)}`,
    );
    assert.deepEqual(
      q1Res.diagnostics.missingApis,
      [],
      `Scenario Q1 must have 0 missingApis, got: ${JSON.stringify(q1Res.diagnostics.missingApis)}`,
    );

    // Q2: MO=false render-event hydrator (CHARACTER_MESSAGE_RENDERED + 60ms async settle + hasRenderListener: true)
    const q2Res = await bundleGPage.evaluate(
      ({ baseUrl: b, seed: s }) => {
        return new Promise((resolveQ2, rejectQ2) => {
          const timeout = setTimeout(() => rejectQ2(new Error("Timeout waiting for Bundle G Q2")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.style.width = "100%";
          iframe.style.height = "120px";
          const id = "sc_bundle_g_q2_render_hydrator";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          const q2HostHtml = `
            <div id="elaina-script-host-slot"></div>
            <script>
              // Intentionally MO=false: listens ONLY to CHARACTER_MESSAGE_RENDERED with 60ms async mutation
              eventOn(tavern_events.CHARACTER_MESSAGE_RENDERED, (mesId) => {
                setTimeout(() => {
                  const chat = document.getElementById("chat");
                  if (!chat) return;
                  chat.querySelectorAll("[data-q2-hydratable]").forEach((el) => {
                    el.setAttribute("data-q2-hydrated", "1");
                    el.textContent = "HYDRATED_BY_RENDER_EVENT_" + String(mesId);
                  });
                }, 60);
              });
            </script>
          `;

          let capability = null;
          let hydrateResponse = null;
          let hydrateSent = false;

          const maybeFinish = () => {
            if (capability && hydrateResponse) {
              clearTimeout(timeout);
              window.removeEventListener("message", onMsg);
              resolveQ2({ capability, hydrateResponse });
            }
          };

          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: q2HostHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                b,
              );
            } else if (d.type === "elaina_session_hydration_capability" && d.capability) {
              capability = d.capability;
              maybeFinish();
            } else if (d.type === "elaina_sandbox_scripts_ready") {
              if (d.sessionHydrationCapability) capability = d.sessionHydrationCapability;
              if (!hydrateSent) {
                hydrateSent = true;
                iframe.contentWindow.postMessage(
                  {
                    channel: "elaina_sandbox_v1",
                    instanceId: id,
                    type: "elaina_session_hydrate_request",
                    requestId: "req_q2_mo_false",
                    messageId: 7,
                    fragments: {
                      frag_q2: '<div data-q2-hydratable="1">raw</div>',
                    },
                  },
                  b,
                );
              }
            } else if (d.type === "elaina_session_hydrate_response" && d.requestId === "req_q2_mo_false") {
              hydrateResponse = d;
              maybeFinish();
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);
        });
      },
      { baseUrl, seed },
    );
    assert.equal(
      q2Res.capability?.hasRenderListener,
      true,
      `MO=false render-event hydrator must report hasRenderListener: true, got: ${JSON.stringify(q2Res.capability)}`,
    );
    assert.equal(
      q2Res.capability?.hasDomObserver,
      false,
      `MO=false render-event hydrator must report hasDomObserver: false, got: ${JSON.stringify(q2Res.capability)}`,
    );
    assert.ok(
      String(q2Res.hydrateResponse?.fragments?.frag_q2 ?? "").includes("HYDRATED_BY_RENDER_EVENT_7") &&
        String(q2Res.hydrateResponse?.fragments?.frag_q2 ?? "").includes('data-q2-hydrated="1"'),
      `Adaptive settle must capture 60ms CHARACTER_MESSAGE_RENDERED hydration, got: ${JSON.stringify(q2Res.hydrateResponse)}`,
    );

    // Q3: buildHostMountSlotWidgetHtml interactive stub slot inside sandbox iframe with working button click
    const q3Setup = await bundleGPage.evaluate(
      ({ baseUrl: b, seed: s, slotDocHtml }) => {
        return new Promise((resolveQ3, rejectQ3) => {
          const timeout = setTimeout(() => rejectQ3(new Error("Timeout waiting for Bundle G Q3 slot mount")), 10000);
          const mount = document.getElementById("mount");
          mount.innerHTML = "";
          const iframe = document.createElement("iframe");
          iframe.id = "bundle-g-q3-frame";
          iframe.style.width = "100%";
          iframe.style.height = "220px";
          const id = "sc_bundle_g_q3_host_mount_slot";
          iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

          let lastDiagnostics = null;
          const onMsg = (ev) => {
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: slotDocHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                b,
              );
            } else if (d.type === "elaina_sandbox_diagnostics") {
              lastDiagnostics = d.diagnostics;
            }
          };
          window.addEventListener("message", onMsg);
          mount.appendChild(iframe);

          window.__bundleGQ3 = {
            getDiagnostics: () => lastDiagnostics,
            cleanup: () => {
              clearTimeout(timeout);
              window.removeEventListener("message", onMsg);
            },
          };

          const poll = setInterval(() => {
            try {
              const btn = iframe.contentDocument?.getElementById("q3-action-btn");
              if (btn && lastDiagnostics) {
                clearInterval(poll);
                clearTimeout(timeout);
                resolveQ3({ mounted: true, initialCount: iframe.contentDocument?.getElementById("q3-count")?.textContent });
              }
            } catch {
              // ignore
            }
          }, 35);
        });
      },
      { baseUrl, seed, slotDocHtml: hostMountSlotHtml },
    );
    assert.equal(q3Setup.mounted, true, "buildHostMountSlotWidgetHtml stub slot must mount #q3-action-btn");
    assert.equal(q3Setup.initialCount, "0", "Q3 slot counter must start at 0");

    const q3Frame = bundleGPage.frameLocator("#bundle-g-q3-frame");
    await q3Frame.locator("#q3-action-btn").click();
    await bundleGPage.waitForFunction(
      () => document.getElementById("bundle-g-q3-frame")?.contentDocument?.getElementById("q3-count")?.textContent === "1",
      null,
      { timeout: 5000 },
    );
    const q3After = await bundleGPage.evaluate(() => {
      const doc = document.getElementById("bundle-g-q3-frame")?.contentDocument;
      const diag = window.__bundleGQ3.getDiagnostics();
      window.__bundleGQ3.cleanup();
      return {
        count: doc?.getElementById("q3-count")?.textContent || "",
        clickedAttr: doc?.getElementById("q3-action-btn")?.getAttribute("data-clicked") || "",
        scriptErrors: diag?.scriptErrors || [],
      };
    });
    assert.equal(q3After.count, "1", `Q3 button click handler must increment counter to 1, got: ${JSON.stringify(q3After)}`);
    assert.equal(q3After.clickedAttr, "1", "Q3 button click handler must set data-clicked='1'");
    assert.deepEqual(
      q3After.scriptErrors,
      [],
      `Q3 host-mount slot must run with 0 scriptErrors, got: ${JSON.stringify(q3After.scriptErrors)}`,
    );

    // Q4: True cross-origin (`localhost` -> `127.0.0.1`) hidden/clipped session-script overlay unclipping
    // Verifies `scheduleSessionOverlayScan` + boot emit do NOT deadlock when Blink suspends `rAF`
    // inside a zero-painted (`opacity: 0; clip-path: inset(100%)`) cross-origin iframe.
    const crossOriginParentUrl = `http://localhost:${address.port}`;
    const q4Page = await bundleGContext.newPage();
    await q4Page.goto(`${crossOriginParentUrl}/harness.html`);
    const q4Res = await q4Page.evaluate(
      ({ iframeOrigin, parentOrigin, seed: s }) => {
        return new Promise((resolveQ4, rejectQ4) => {
          const timeout = setTimeout(
            () => rejectQ4(new Error("Timeout waiting for cross-origin Q4 session overlay unclipping")),
            10000,
          );
          const mount = document.getElementById("mount");
          mount.innerHTML = "";

          // Mirror TheaterSessionScriptHost.tsx initial zero-painted overlay wrapper exactly.
          const wrapper = document.createElement("div");
          wrapper.id = "q4-overlay-wrapper";
          wrapper.style.position = "fixed";
          wrapper.style.inset = "0";
          wrapper.style.zIndex = "45";
          wrapper.style.opacity = "0";
          wrapper.style.pointerEvents = "none";
          wrapper.style.clipPath = "inset(100%)";

          const inner = document.createElement("div");
          inner.style.width = "100%";
          inner.style.height = "100%";

          const iframe = document.createElement("iframe");
          iframe.id = "bundle-g-q4-cross-origin-frame";
          iframe.setAttribute("sandbox", "allow-scripts allow-same-origin");
          iframe.style.display = "block";
          iframe.style.width = "100%";
          iframe.style.height = "100%";
          iframe.style.border = "0";
          const id = "sc_bundle_g_q4_cross_origin_overlay";
          iframe.src = `${iframeOrigin}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(parentOrigin)}`;

          inner.appendChild(iframe);
          wrapper.appendChild(inner);
          mount.appendChild(wrapper);

          const overlayEvents = [];
          let lastDiagnostics = null;
          let settled = false;

          const finish = () => {
            if (settled) return;
            settled = true;
            clearTimeout(timeout);
            window.removeEventListener("message", onMsg);
            resolveQ4({
              parentOrigin: window.location.origin,
              iframeOrigin,
              overlayEvents,
              wrapperOpacity: window.getComputedStyle(wrapper).opacity,
              wrapperClipPath: window.getComputedStyle(wrapper).clipPath,
              wrapperPointerEvents: window.getComputedStyle(wrapper).pointerEvents,
              scriptErrors: lastDiagnostics?.scriptErrors || [],
            });
          };

          const sessionHostHtml = [
            "<!DOCTYPE html><html><head><meta charset='UTF-8'/><style>",
            "html,body{margin:0;padding:0;background:transparent;}",
            "#q4-floating-fab{position:fixed;left:24px;top:360px;width:52px;height:52px;border-radius:16px;background:#1e293b;color:#fff;display:flex;align-items:center;justify-content:center;z-index:2147483640;}",
            "#q4-late-fab{position:fixed;right:24px;top:360px;width:44px;height:44px;border-radius:12px;background:#0f766e;color:#fff;display:flex;align-items:center;justify-content:center;z-index:2147483640;}",
            "</style></head><body>",
            "<div id='elaina-script-host-slot'></div>",
            "<script>",
            "(function(){",
            "  setTimeout(function(){",
            "    var fab = document.createElement('div');",
            "    fab.id = 'q4-floating-fab';",
            "    fab.setAttribute('role', 'button');",
            "    fab.textContent = 'FAB';",
            "    document.documentElement.appendChild(fab);",
            "  }, 80);",
            "  setTimeout(function(){",
            "    var late = document.createElement('div');",
            "    late.id = 'q4-late-fab';",
            "    late.setAttribute('role', 'button');",
            "    late.textContent = 'LATE';",
            "    document.documentElement.appendChild(late);",
            "  }, 220);",
            "})();",
            "</script></body></html>",
          ].join("");

          const onMsg = (ev) => {
            if (ev.origin !== iframeOrigin) return;
            const d = ev.data;
            if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
            if (d.type === "elaina_sandbox_ready") {
              iframe.contentWindow.postMessage(
                {
                  channel: "elaina_sandbox_v1",
                  instanceId: id,
                  type: "elaina_sandbox_mount",
                  html: sessionHostHtml,
                  seed: s,
                  proxyAvailable: true,
                  vendorBasePath: "/vendor",
                },
                iframeOrigin,
              );
            } else if (d.type === "elaina_sandbox_diagnostics") {
              lastDiagnostics = d.diagnostics;
            } else if (d.type === "elaina_session_overlay_state" && d.overlay) {
              overlayEvents.push(d.overlay);
              if (d.overlay.hasVisibleUi && Array.isArray(d.overlay.rects) && d.overlay.rects.length > 0) {
                const r = d.overlay.rects[0];
                wrapper.style.opacity = "1";
                wrapper.style.pointerEvents = "auto";
                wrapper.style.clipPath = `inset(${r.top}px ${Math.max(0, window.innerWidth - r.right)}px ${Math.max(0, window.innerHeight - r.bottom)}px ${r.left}px round 16px)`;
              }
              if (d.overlay.rects && d.overlay.rects.length >= 2) {
                finish();
              }
            }
          };
          window.addEventListener("message", onMsg);
        });
      },
      { iframeOrigin: baseUrl, parentOrigin: crossOriginParentUrl, seed },
    );
    assert.notEqual(
      q4Res.parentOrigin,
      q4Res.iframeOrigin,
      "Q4 test must execute across genuinely distinct origins (localhost vs 127.0.0.1)",
    );
    const visibleOverlayEvents = q4Res.overlayEvents.filter((ov) => ov.hasVisibleUi);
    assert.ok(
      visibleOverlayEvents.length >= 2,
      `Q4 must emit visible overlay states for both async cross-origin FABs while clipped, got: ${JSON.stringify(q4Res)}`,
    );
    const firstOverlay = visibleOverlayEvents[0];
    assert.ok(
      Array.isArray(firstOverlay.rects) &&
        firstOverlay.rects.some((r) => r.left <= 24 && r.right >= 76 && r.top <= 360 && r.bottom >= 412),
      `Q4 first visible overlay rects must cover #q4-floating-fab (24,360,52x52), got: ${JSON.stringify(firstOverlay.rects)}`,
    );
    const finalOverlay = visibleOverlayEvents[visibleOverlayEvents.length - 1];
    assert.ok(
      Array.isArray(finalOverlay.rects) && finalOverlay.rects.length >= 2,
      `Q4 post-boot delayed FAB must also be reported without rAF latch deadlock, got: ${JSON.stringify(finalOverlay)}`,
    );
    assert.equal(q4Res.wrapperOpacity, "1", "Q4 overlay wrapper must unhide to opacity=1");
    assert.equal(q4Res.wrapperPointerEvents, "auto", "Q4 overlay wrapper must enable pointer-events");
    assert.ok(
      q4Res.wrapperClipPath && !q4Res.wrapperClipPath.includes("100%"),
      `Q4 overlay wrapper clip-path must unclip from inset(100%), got: ${q4Res.wrapperClipPath}`,
    );
    assert.deepEqual(
      q4Res.scriptErrors,
      [],
      `Q4 cross-origin session host must run with 0 scriptErrors, got: ${JSON.stringify(q4Res.scriptErrors)}`,
    );
    await q4Page.close();

    // Q5: Card `body { display: flex; justify-content: center }` & `body { display: grid; place-items: center }`
    // layout forwarding onto `#elaina-sandbox-root` (Track 19B)
    const q5Page = await bundleGContext.newPage();
    await q5Page.setViewportSize({ width: 1000, height: 700 });
    await q5Page.goto(`${baseUrl}/harness.html`);
    const q5Res = await q5Page.evaluate(
      ({ baseUrl: b, seed: s }) => {
        const mountAndMeasure = (id, cardHtml, selector) =>
          new Promise((resolveCase, rejectCase) => {
            const timeout = setTimeout(
              () => rejectCase(new Error(`Timeout waiting for Q5 case ${id}`)),
              10000,
            );
            const mount = document.getElementById("mount");
            mount.innerHTML = "";
            const iframe = document.createElement("iframe");
            iframe.style.width = "100%";
            iframe.style.height = "260px";
            iframe.style.border = "0";
            iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

            let lastHeightMsg = null;
            const onMsg = (ev) => {
              const d = ev.data;
              if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
              if (d.type === "elaina_sandbox_ready") {
                iframe.contentWindow.postMessage(
                  {
                    channel: "elaina_sandbox_v1",
                    instanceId: id,
                    type: "elaina_sandbox_mount",
                    html: cardHtml,
                    seed: s,
                    proxyAvailable: true,
                    vendorBasePath: "/vendor",
                  },
                  b,
                );
              } else if (d.type === "elaina_iframe_height") {
                lastHeightMsg = d;
              } else if (d.type === "elaina_sandbox_scripts_ready") {
                setTimeout(() => {
                  try {
                    const doc = iframe.contentDocument;
                    const inner = doc?.querySelector(selector);
                    const root = doc?.getElementById("elaina-sandbox-root");
                    const winW = iframe.contentWindow?.innerWidth || 0;
                    const rect = inner ? inner.getBoundingClientRect() : null;
                    clearTimeout(timeout);
                    window.removeEventListener("message", onMsg);
                    resolveCase({
                      winW,
                      leftMargin: rect ? Math.round(rect.left) : -1,
                      rightMargin: rect ? Math.round(winW - rect.right) : -1,
                      width: rect ? Math.round(rect.width) : 0,
                      rootDisplay: root ? iframe.contentWindow.getComputedStyle(root).display : "",
                      rootSynced: root?.dataset?.elainaBodyLayoutSynced || "",
                      contentInsetRight: lastHeightMsg?.contentInsetRight ?? null,
                    });
                  } catch (err) {
                    clearTimeout(timeout);
                    window.removeEventListener("message", onMsg);
                    rejectCase(err);
                  }
                }, 120);
              }
            };
            window.addEventListener("message", onMsg);
            mount.appendChild(iframe);
          });

        const flexHtml = [
          "<!DOCTYPE html><html><head><meta charset='UTF-8'/><style>",
          "body { display: flex; justify-content: center; padding: 6px; }",
          ".inner { width: 100%; max-width: 580px; padding: 16px; border: 1px solid #cbd5e1; background: #fff; }",
          "</style></head><body><div class='inner'>Flex centered card widget</div></body></html>",
        ].join("");

        const gridHtml = [
          "<!DOCTYPE html><html><head><meta charset='UTF-8'/><style>",
          "body { display: grid; place-items: center; padding: 8px; }",
          ".grid-inner { width: 100%; max-width: 520px; padding: 16px; border: 1px solid #cbd5e1; background: #fff; }",
          "</style></head><body><div class='grid-inner'>Grid centered card widget</div></body></html>",
        ].join("");

        return (async () => {
          const flexCase = await mountAndMeasure("sc_bundle_g_q5_flex_center", flexHtml, ".inner");
          const gridCase = await mountAndMeasure("sc_bundle_g_q5_grid_center", gridHtml, ".grid-inner");
          return { flexCase, gridCase };
        })();
      },
      { baseUrl, seed },
    );
    assert.equal(q5Res.flexCase.rootDisplay, "flex", `Q5 flex card must forward display:flex onto #elaina-sandbox-root, got: ${JSON.stringify(q5Res.flexCase)}`);
    assert.equal(q5Res.flexCase.rootSynced, "1", "Q5 flex card must mark dataset.elainaBodyLayoutSynced='1'");
    assert.ok(
      q5Res.flexCase.leftMargin > 100 &&
        Math.abs(q5Res.flexCase.leftMargin - q5Res.flexCase.rightMargin) <= 4,
      `Q5 flex card .inner must be horizontally centered inside wide viewport, got: ${JSON.stringify(q5Res.flexCase)}`,
    );
    assert.equal(q5Res.gridCase.rootDisplay, "grid", `Q5 grid card must forward display:grid onto #elaina-sandbox-root, got: ${JSON.stringify(q5Res.gridCase)}`);
    assert.equal(q5Res.gridCase.rootSynced, "1", "Q5 grid card must mark dataset.elainaBodyLayoutSynced='1'");
    assert.ok(
      q5Res.gridCase.leftMargin > 100 &&
        Math.abs(q5Res.gridCase.leftMargin - q5Res.gridCase.rightMargin) <= 4,
      `Q5 grid card .grid-inner must be horizontally centered inside wide viewport, got: ${JSON.stringify(q5Res.gridCase)}`,
    );
    await q5Page.close();

    // Q6: Decorative ambient `<canvas>` + script-populated tall page must NOT lock `#elaina-sandbox-root`
    // to `--elaina-stage-vh` (and any pre-script percent-height promotion must auto-demote when tall content mounts).
    const q6Page = await bundleGContext.newPage();
    await q6Page.setViewportSize({ width: 1000, height: 700 });
    await q6Page.goto(`${baseUrl}/harness.html`);
    const q6Res = await q6Page.evaluate(
      ({ baseUrl: b, seed: s }) => {
        const mountAndMeasure = (id, cardHtml) =>
          new Promise((resolveCase, rejectCase) => {
            const timeout = setTimeout(
              () => rejectCase(new Error(`Timeout waiting for Q6 case ${id}`)),
              10000,
            );
            const mount = document.getElementById("mount");
            mount.innerHTML = "";
            const iframe = document.createElement("iframe");
            iframe.style.width = "100%";
            iframe.style.height = "580px";
            iframe.style.border = "0";
            iframe.src = `${b}/host.html?id=${encodeURIComponent(id)}&parentOrigin=${encodeURIComponent(b)}`;

            let lastReportedHeight = 0;
            const onMsg = (ev) => {
              const d = ev.data;
              if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
              if (d.type === "elaina_sandbox_ready") {
                iframe.contentWindow.postMessage(
                  {
                    channel: "elaina_sandbox_v1",
                    instanceId: id,
                    type: "elaina_sandbox_visible_viewport",
                    top: 0,
                    height: 580,
                    stageHeight: 580,
                  },
                  b,
                );
                iframe.contentWindow.postMessage(
                  {
                    channel: "elaina_sandbox_v1",
                    instanceId: id,
                    type: "elaina_sandbox_mount",
                    html: cardHtml,
                    seed: s,
                    proxyAvailable: true,
                    vendorBasePath: "/vendor",
                  },
                  b,
                );
              } else if (d.type === "elaina_iframe_height" && typeof d.height === "number") {
                lastReportedHeight = Math.ceil(d.height);
                iframe.style.height = `${lastReportedHeight}px`;
              } else if (d.type === "elaina_sandbox_scripts_ready") {
                setTimeout(() => {
                  try {
                    const doc = iframe.contentDocument;
                    const root = doc?.getElementById("elaina-sandbox-root");
                    const bodyRect = doc?.body?.getBoundingClientRect();
                    const rootRect = root?.getBoundingClientRect();
                    clearTimeout(timeout);
                    window.removeEventListener("message", onMsg);
                    resolveCase({
                      reportedHeight: lastReportedHeight,
                      bodyHeight: bodyRect ? Math.round(bodyRect.height) : 0,
                      rootHeight: rootRect ? Math.round(rootRect.height) : 0,
                      rootPromoted: root?.dataset?.elainaPercentRootPromoted || "",
                      rootInlineHeight: root?.style?.height || "",
                    });
                  } catch (err) {
                    clearTimeout(timeout);
                    window.removeEventListener("message", onMsg);
                    rejectCase(err);
                  }
                }, 160);
              }
            };
            window.addEventListener("message", onMsg);
            mount.appendChild(iframe);
          });

        const decorativeCanvasHtml = [
          "<!DOCTYPE html><html><head><meta charset='UTF-8'/><style>",
          ".shell { position: relative; width: 100%; }",
          ".ambient { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }",
          "</style></head><body>",
          "<div class='shell'>",
          "  <canvas class='ambient' aria-hidden='true'></canvas>",
          "  <div id='app'></div>",
          "</div>",
          "<script>",
          "  var app = document.getElementById('app');",
          "  var tall = document.createElement('div');",
          "  tall.id = 'tall-content';",
          "  tall.style.height = '1220px';",
          "  tall.textContent = 'Tall script-rendered opening content';",
          "  app.appendChild(tall);",
          "</script></body></html>",
        ].join("");

        const promotedThenDemotedHtml = [
          "<!DOCTYPE html><html><head><meta charset='UTF-8'/><style>",
          "html, body { height: 100%; }",
          "</style></head><body>",
          "<div id='shell'><canvas id='interactive-canvas' width='10' height='10'></canvas><div id='app'></div></div>",
          "<script>",
          "  var app = document.getElementById('app');",
          "  var tall = document.createElement('div');",
          "  tall.style.height = '1260px';",
          "  tall.textContent = 'Tall content after percent-root promotion';",
          "  app.appendChild(tall);",
          "</script></body></html>",
        ].join("");

        return (async () => {
          const decorativeCase = await mountAndMeasure("sc_bundle_g_q6_decorative_canvas", decorativeCanvasHtml);
          const demoteCase = await mountAndMeasure("sc_bundle_g_q6_demote_promoted_root", promotedThenDemotedHtml);
          return { decorativeCase, demoteCase };
        })();
      },
      { baseUrl, seed },
    );
    assert.ok(
      q6Res.decorativeCase.bodyHeight >= 1200 && q6Res.decorativeCase.rootHeight >= 1200,
      `Q6a decorative ambient canvas must not clip tall script-rendered page at stageVh, got: ${JSON.stringify(q6Res.decorativeCase)}`,
    );
    assert.notEqual(
      q6Res.decorativeCase.rootPromoted,
      "1",
      `Q6a decorative ambient canvas must not leave elainaPercentRootPromoted='1', got: ${JSON.stringify(q6Res.decorativeCase)}`,
    );
    assert.ok(
      q6Res.demoteCase.bodyHeight >= 1250 && q6Res.demoteCase.rootHeight >= 1250,
      `Q6b pre-script promoted percent root must auto-demote once tall content mounts, got: ${JSON.stringify(q6Res.demoteCase)}`,
    );
    assert.notEqual(
      q6Res.demoteCase.rootPromoted,
      "1",
      `Q6b auto-demote must clear elainaPercentRootPromoted, got: ${JSON.stringify(q6Res.demoteCase)}`,
    );
    await q6Page.close();

    await bundleGContext.close();

    console.log(
      "Playwright sandbox isolation, lazy-load, /proxy routing, Proxy diagnostics, 20-turn reload, Route A gates, WOFF2 font loading, split TheaterWindow interactive smoke, Mobile 390x844 & Sync Modal, Meowssiah/ParentDoc shims, and Bundle G checks (Scenarios A-N, M2, P, Q) passed.",
    );
  } finally {
    await browser.close();
    server.close();
  }
}

await runUnitChecks();
await runPlaywrightSandboxChecks();
