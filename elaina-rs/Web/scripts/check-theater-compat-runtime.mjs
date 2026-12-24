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

  // Serve built dist/sandbox/* on 127.0.0.1 with mock /proxy endpoint
  const server = createServer((req, res) => {
    const reqUrl = new URL(req.url || "/", "http://127.0.0.1");
    if (reqUrl.pathname === "/harness.html") {
      res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
      res.end("<!doctype html><html><body style='margin:0'><div id='mount'></div></body></html>");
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
    if (reqUrl.pathname === "/host.html" || reqUrl.pathname === "/sandbox/host.html") {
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

    console.log("Playwright sandbox isolation, lazy-load, /proxy routing, Proxy diagnostics, 20-turn reload & Route A real-pattern gates (Scenarios A-J) passed.");
  } finally {
    await browser.close();
    server.close();
  }
}

await runUnitChecks();
await runPlaywrightSandboxChecks();
