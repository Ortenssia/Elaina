import assert from "node:assert/strict";
import { createServer } from "node:http";
import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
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
      ],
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
    assert.equal(hostMod.resolveMaxLiveSandboxIframes(1280, "Mozilla/5.0 (Windows NT 10.0)"), 6);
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
        const counters = { sparksCalls: 0, sendCalls: 0, cancelCalls: 0 };
        let pendingSendResolver = null;
        window.__theaterSmokeCounters = counters;

        const roseRaw = [
          "夜风拂过，她轻声道：「我们走吧。」",
          "",
          "",
          "",
          "灯火映在青石板上，脚步声渐渐远去。",
          "```html",
          "<style>.rose-card{background:#FFF7FA;border:1px solid #FF85B3;--accent-color:#EC4899;padding:8px;border-radius:8px;color:#831843}</style>",
          '<div class="rose-card"><img src="https://example.com/missing-avatar.png" width="80" height="80" /><span>玫瑰状态栏</span></div>',
          "<script>TavernHelper.smokeUnsupportedMethod();</script>",
          "```",
        ].join("\n");

        const cyberRaw = [
          "全息终端闪烁着微光，她抬眼望向数据幕墙。",
          "```html",
          "<style>.hud-root{background:#0B1020;border:1px solid #00E5FF;--theme-accent:#06B6D4;color:#E2E8F0;padding:10px;border-radius:8px}</style>",
          '<div class="hud-root" style="background:#0F172A">SYSTEM ONLINE</div>',
          "```",
        ].join("\n");

        const mkSession = (id, cardId, title, turnId, rawOutput) => {
          const turn = {
            id: turnId,
            role: "stage",
            rawOutput,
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
            variables: {},
            chronicles: [],
            memoryTables: [],
            streamOutput: true,
            updatedAt: "2026-12-24T00:01:00Z",
          };
        };

        const sessRose = mkSession("sess_rose", "card_rose", "蔷薇少女", "turn_rose_2", roseRaw);
        const sessCyber = mkSession("sess_cyber", "card_cyber", "赛博终端", "turn_cyber_2", cyberRaw);
        const sessionsById = { sess_rose: sessRose, sess_cyber: sessCyber };

        const stateSnapshot = {
          cards: [
            {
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
              regexScripts: [],
              preferredRenderMode: "tavern_compat",
            },
            {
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
              regexScripts: [],
              preferredRenderMode: "tavern_compat",
            },
          ],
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
          presets: [],
          worldbooks: [],
          personas: [{ id: "p_default", name: "旅人", description: "" }],
          defaultPersonaId: "p_default",
          regexScripts: [],
          modelProfiles: [],
          globalVars: {},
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
            if (norm.startsWith("/fonts/")) return `${base}${norm}`;
            return norm;
          },
          invoke: async (cmd, args = {}) => {
            if (cmd === "get_my_label") return "theater";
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
                return ok(stateSnapshot);
              }
              if (payload.scope === "theater_session") {
                const sid = payload.session_id || payload.sessionId || "sess_rose";
                return ok(sessionsById[sid] || sessRose);
              }
              if (payload.scope === "theater_card_gallery_files") {
                return ok({
                  cardId: payload.card_id || payload.cardId || "card_rose",
                  directory: "",
                  files: [],
                });
              }
              return ok({});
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

    // L2. Verify Adaptive Chameleon Light Rose palette + collapsed paragraph flow + tabular-nums sans metrics
    const lightStageState = await appPage.evaluate(() => {
      const root = document.querySelector(".theater-stage-root");
      const paras = document.querySelectorAll(".tavern-prose-flow > .theater-manuscript-para");
      const hasQuill = Boolean(document.querySelector(".theater-floating-quill"));
      const hasWaxSeal = Boolean(document.querySelector(".theater-wax-seal"));
      return {
        stageTheme: root?.getAttribute("data-stage-theme"),
        pipeline: root?.getAttribute("data-render-pipeline"),
        adaptiveDark: root?.getAttribute("data-adaptive-dark"),
        accent: root?.style.getPropertyValue("--card-accent").trim(),
        accentInk: root?.style.getPropertyValue("--card-accent-ink").trim(),
        paraCount: paras.length,
        hasQuill,
        hasWaxSeal,
      };
    });
    assert.equal(lightStageState.stageTheme, "adaptive");
    assert.equal(lightStageState.pipeline, "tavern_compat");
    assert.equal(lightStageState.adaptiveDark, "0");
    assert.ok(
      lightStageState.accent && lightStageState.accent !== "#4B5563",
      `Expected chromatic rose --card-accent, got: ${JSON.stringify(lightStageState)}`,
    );
    assert.ok(lightStageState.accentInk, "Expected --card-accent-ink set on adaptive light stage");
    assert.equal(
      lightStageState.paraCount,
      2,
      "Collapsed blank-line prose must render as 2 separate <p> blocks inside .tavern-prose-flow",
    );
    assert.equal(lightStageState.hasQuill, false, "Modern tavern_compat stage must not mount floating quill SVG");
    assert.equal(lightStageState.hasWaxSeal, false, "Modern tavern_compat stage must not mount wax seal button");

    // L3. Top-bar 「更多」 dropdown: click open, inspect 4 grouped entries + count, ArrowDown & Escape close
    const moreBtn = appPage.locator('button[aria-haspopup="menu"]');
    await moreBtn.click();
    const moreMenu = appPage.locator('[role="menu"]');
    await moreMenu.waitFor({ state: "visible", timeout: 5000 });
    const moreText = await moreMenu.innerText();
    for (const label of ["备忘", "藏书阁", "工坊", "分支树", "(2)"]) {
      assert.ok(moreText.includes(label), `「更多」 menu must contain ${label}, got: ${moreText}`);
    }
    await appPage.keyboard.press("ArrowDown");
    const firstFocused = await appPage.evaluate(() => document.activeElement?.textContent?.trim() || "");
    assert.ok(firstFocused.includes("备忘"), `First ArrowDown must focus 备忘, got: ${firstFocused}`);
    await appPage.keyboard.press("Escape");
    await moreMenu.waitFor({ state: "hidden", timeout: 3000 });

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
    assert.deepEqual(pageErrors, [], `Split TheaterWindow smoke must have 0 uncaught pageerror exceptions, got: ${pageErrors.join("; ")}`);

    await appContext.close();

    console.log(
      "Playwright sandbox isolation, lazy-load, /proxy routing, Proxy diagnostics, 20-turn reload, Route A gates, WOFF2 font loading & split TheaterWindow interactive smoke (Scenarios A-L) passed.",
    );
  } finally {
    await browser.close();
    server.close();
  }
}

await runUnitChecks();
await runPlaywrightSandboxChecks();
