#!/usr/bin/env node
/**
 * Real headless-Chromium regression harness for floating `position: fixed` Bento status bars,
 * upward-expanding `position: absolute; bottom: 100%` map flyouts, script-injected `<style>` vh
 * rewriting in `document.head`, draggable floating islands, and async Shadow DOM late-mount
 * health recovery inside the built `dist/sandbox/host.html` + `dist/sandbox/bridge.js`.
 */
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { launchTestBrowser } from "./lib/playwright-browser.mjs";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const distDir = join(webRoot, "dist");
const sandboxDistDir = join(distDir, "sandbox");

const MIME_BY_EXT = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
};

function startSandboxServer() {
  return new Promise((resolveServer) => {
    const server = createServer((req, res) => {
      const reqUrl = new URL(req.url || "/", "http://127.0.0.1");
      if (reqUrl.pathname === "/parent.html") {
        res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
        res.end("<!doctype html><html><body style='margin:0'><div id='mount'></div></body></html>");
        return;
      }
      const rel = reqUrl.pathname.replace(/^\/+/, "");
      const filePath = join(distDir, rel);
      const fallbackPath = join(sandboxDistDir, rel);
      const resolvedPath =
        existsSync(filePath) && statSync(filePath).isFile()
          ? filePath
          : existsSync(fallbackPath) && statSync(fallbackPath).isFile()
            ? fallbackPath
            : null;
      if (resolvedPath) {
        res.writeHead(200, { "Content-Type": MIME_BY_EXT[extname(resolvedPath)] || "application/octet-stream" });
        res.end(readFileSync(resolvedPath));
        return;
      }
      res.writeHead(404);
      res.end("Not found");
    });
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolveServer({ server, baseUrl: `http://127.0.0.1:${addr.port}` });
    });
  });
}

const { server, baseUrl } = await startSandboxServer();
let browser = null;

try {
  browser = await launchTestBrowser();
  const page = await browser.newPage({ viewport: { width: 1280, height: 960 } });
  await page.goto(`${baseUrl}/parent.html`, { waitUntil: "domcontentloaded" });

  // Case 1: Desktop fixed bottom Bento dock (on document.body, emptied #elaina-sandbox-root)
  // with script-injected <style> in document.head using `min(62vh, 580px)` and upward
  // `position: absolute; bottom: 100%` 2.5D map flyout.
  const case1 = await page.evaluate(
    ({ b }) =>
      new Promise((resolveCase, rejectCase) => {
        const id = "bento_dock_case1";
        const timeout = setTimeout(() => rejectCase(new Error("Case 1 timeout")), 15000);
        const mount = document.getElementById("mount");
        mount.innerHTML = "";
        const iframe = document.createElement("iframe");
        iframe.style.cssText = "display:block;width:960px;height:180px;border:0;";
        iframe.src = `${b}/host.html?id=${id}&parentOrigin=${encodeURIComponent(b)}`;
        mount.appendChild(iframe);

        const healthReports = [];
        const heightHistory = [];

        const html = `
          <div id="chat"><div class="mes" mesid="0" is_user="false"><div class="mes_text">
            <div data-bento-slot><div data-boot-hint>加载中…</div></div>
          </div></div></div>
          <script>
            (function () {
              const st = document.createElement("style");
              st.id = "synth-bento-css";
              st.textContent = [
                "[data-bento-slot]:empty { display: none; }",
                "#synth-dock { position: fixed; left: 50%; transform: translateX(-50%); bottom: 12px; width: min(920px, calc(100vw - 24px)); z-index: 2400; }",
                ".synth-bar { height: 52px; display: flex; align-items: center; justify-content: space-between; padding: 0 14px; background: #191624; color: #f6f1fb; border-radius: 14px; }",
                ".synth-flyout { position: absolute; left: 0; right: 0; bottom: 100%; margin-bottom: 8px; max-height: min(62vh, 580px); display: flex; flex-direction: column; overflow: hidden; background: #171422; color: #f6f1fb; border-radius: 16px; animation: synthFlyUp .16s ease; }",
                "@keyframes synthFlyUp { from { opacity: 0; transform: translateY(10px); } to { opacity: 1; transform: translateY(0); } }",
                ".synth-fly-head { height: 38px; flex: 0 0 auto; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; }",
                ".synth-fly-body { flex: 1 1 auto; overflow-y: auto; padding: 10px 12px; }",
                ".synth-map-stage { width: 100%; height: min(460px, 50vh); min-height: 330px; background: #222638; display: flex; align-items: center; justify-content: center; }"
              ].join("\\n");
              document.head.appendChild(st);

              const slot = document.querySelector("[data-bento-slot]");
              if (slot) slot.innerHTML = "";

              const dock = document.createElement("div");
              dock.id = "synth-dock";
              const bar = document.createElement("div");
              bar.className = "synth-bar";
              const title = document.createElement("span");
              title.textContent = "Bento 状态栏 · 浴室";
              const btn = document.createElement("button");
              btn.id = "btn-toggle-map";
              btn.type = "button";
              btn.textContent = "2.5D 地图";
              bar.appendChild(title);
              bar.appendChild(btn);
              dock.appendChild(bar);
              document.body.appendChild(dock);

              let flyout = null;
              btn.addEventListener("click", () => {
                if (flyout) {
                  flyout.remove();
                  flyout = null;
                  return;
                }
                flyout = document.createElement("div");
                flyout.className = "synth-flyout";
                flyout.id = "synth-flyout";
                flyout.innerHTML =
                  '<div class="synth-fly-head"><strong>南庆 2.5D 实景地图 · 浴室</strong><button id="btn-close-map" type="button">收起</button></div>' +
                  '<div class="synth-fly-body"><div class="synth-map-stage" id="synth-map-stage"><canvas width="400" height="320"></canvas></div></div>';
                dock.insertBefore(flyout, bar);
                flyout.querySelector("#btn-close-map").addEventListener("click", () => {
                  flyout.remove();
                  flyout = null;
                });
              });
            })();
          <\/script>
        `;

        const seed = {
          statData: {},
          variables: {},
          chatMessages: [],
          currentMessageId: 0,
          lastMessageId: 0,
          personaName: "旅人",
        };

        let expandedDone = false;
        let collapsedBackDone = false;
        let snapshotCollapsed = null;
        let snapshotExpanded = null;

        const onMsg = (ev) => {
          const d = ev.data;
          if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
          if (d.type === "elaina_sandbox_ready") {
            iframe.contentWindow.postMessage(
              { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_visible_viewport", top: 0, height: 900, stageHeight: 900 },
              "*",
            );
            iframe.contentWindow.postMessage(
              { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_mount", html, seed, proxyAvailable: false, vendorBasePath: "/vendor" },
              "*",
            );
          } else if (d.type === "elaina_iframe_height") {
            heightHistory.push(d.height);
            const applied = Math.max(180, Math.min(16000, Math.ceil(d.height)));
            iframe.style.height = `${applied}px`;
          } else if (d.type === "elaina_sandbox_health") {
            healthReports.push(d.health);
            if (!expandedDone && d.health.phase === "early") {
              expandedDone = true;
              const doc = iframe.contentDocument;
              snapshotCollapsed = {
                earlyHealth: d.health,
                styleText: doc.getElementById("synth-bento-css")?.textContent || "",
                reportedHeight: heightHistory[heightHistory.length - 1] || 0,
                iframeHeight: parseInt(iframe.style.height, 10),
              };
              const heightCountBeforeExpand = heightHistory.length;
              doc.getElementById("btn-toggle-map").click();
              setTimeout(() => {
                const flyRect = doc.getElementById("synth-flyout").getBoundingClientRect();
                const stageRect = doc.getElementById("synth-map-stage").getBoundingClientRect();
                const dockRect = doc.getElementById("synth-dock").getBoundingClientRect();
                snapshotExpanded = {
                  reportedHeight: heightHistory[heightHistory.length - 1] || 0,
                  iframeHeight: parseInt(iframe.style.height, 10),
                  heightUpdatesDuringExpand: heightHistory.length - heightCountBeforeExpand,
                  flyTop: Math.round(flyRect.top),
                  flyHeight: Math.round(flyRect.height),
                  stageHeight: Math.round(stageRect.height),
                  dockBottom: Math.round(dockRect.bottom),
                };
                doc.getElementById("btn-close-map").click();
                setTimeout(() => {
                  collapsedBackDone = true;
                  clearTimeout(timeout);
                  window.removeEventListener("message", onMsg);
                  resolveCase({
                    snapshotCollapsed,
                    snapshotExpanded,
                    reCollapsedReportedHeight: heightHistory[heightHistory.length - 1] || 0,
                    reCollapsedIframeHeight: parseInt(iframe.style.height, 10),
                    healthReports,
                    totalHeightUpdates: heightHistory.length,
                  });
                }, 350);
              }, 450);
            }
          }
        };
        window.addEventListener("message", onMsg);
      }),
    { b: baseUrl },
  );

  assert.equal(case1.snapshotCollapsed.earlyHealth.emptyRender, false, `Case 1 must NOT report emptyRender: ${JSON.stringify(case1)}`);
  assert.ok(case1.snapshotCollapsed.earlyHealth.visibleElements >= 1, `Case 1 must count visible dock controls: ${JSON.stringify(case1)}`);
  assert.ok(
    !case1.snapshotCollapsed.styleText.includes("62vh") &&
      !case1.snapshotCollapsed.styleText.includes("50vh") &&
      case1.snapshotCollapsed.styleText.includes("--elaina-stage-vh"),
    `Case 1 must rewrite vh units in dynamically injected document.head <style>: ${case1.snapshotCollapsed.styleText}`,
  );
  assert.ok(
    case1.snapshotExpanded.reportedHeight >= 520 &&
      case1.snapshotExpanded.flyTop >= 0 &&
      case1.snapshotExpanded.stageHeight >= 330 &&
      case1.snapshotExpanded.heightUpdatesDuringExpand <= 6,
    `Case 1 expanded map flyout must be completely unclipped without resize loop: ${JSON.stringify(case1.snapshotExpanded)}`,
  );
  assert.ok(
    case1.reCollapsedReportedHeight <= 120 && case1.reCollapsedIframeHeight === 180,
    `Case 1 must shrink cleanly back when collapsed: ${JSON.stringify(case1)}`,
  );
  console.log("PASS  Case 1: Fixed Bento dock + upward 2.5D map flyout + dynamic head <style> vh rewrite", case1.snapshotExpanded);

  // Case 2: Narrow side-wing floating island (position: fixed with explicit style.top)
  const case2 = await page.evaluate(
    ({ b }) =>
      new Promise((resolveCase, rejectCase) => {
        const id = "bento_island_case2";
        const timeout = setTimeout(() => rejectCase(new Error("Case 2 timeout")), 15000);
        const mount = document.getElementById("mount");
        mount.innerHTML = "";
        const iframe = document.createElement("iframe");
        iframe.style.cssText = "display:block;width:420px;height:260px;border:0;";
        iframe.src = `${b}/host.html?id=${id}&parentOrigin=${encodeURIComponent(b)}`;
        mount.appendChild(iframe);

        const heightHistory = [];
        const html = `
          <div data-bento-slot></div>
          <script>
            (function () {
              const st = document.createElement("style");
              st.textContent = [
                "#island-host { position: fixed; left: 8px; z-index: 2500; width: 400px; }",
                ".isl-card { background: #1a1624; color: #f6f1fb; border-radius: 18px; overflow: hidden; }",
                ".isl-cap { height: 50px; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; }",
                ".isl-body { max-height: min(54dvh, 470px); overflow-y: auto; padding: 10px; }",
                ".isl-map { height: min(440px, 56dvh); min-height: 320px; background: #262b40; }"
              ].join("\\n");
              document.head.appendChild(st);

              const host = document.createElement("div");
              host.id = "island-host";
              const card = document.createElement("div");
              card.className = "isl-card";
              card.innerHTML = '<div class="isl-cap"><span>浮岛状态栏</span><button id="isl-toggle" type="button">地图</button></div>';
              host.appendChild(card);
              document.body.appendChild(host);

              let bodyEl = null;
              const positionHost = () => {
                const vh = Math.max(260, window.innerHeight || 260);
                const h = Math.round(host.getBoundingClientRect().height || 50);
                const minT = 46;
                const maxT = Math.max(minT, vh - 10 - h);
                const anchorBY = 98 + Math.max(0, vh - 108) * 0.78;
                const top = Math.round(Math.max(minT, Math.min(maxT, anchorBY - h)));
                host.style.top = top + "px";
              };
              positionHost();
              window.addEventListener("resize", positionHost);

              card.querySelector("#isl-toggle").addEventListener("click", () => {
                if (bodyEl) {
                  bodyEl.remove();
                  bodyEl = null;
                } else {
                  bodyEl = document.createElement("div");
                  bodyEl.className = "isl-body";
                  bodyEl.id = "isl-body";
                  bodyEl.innerHTML = '<div class="isl-map" id="isl-map">2.5D 室内地图</div>';
                  card.insertBefore(bodyEl, card.firstChild);
                }
                positionHost();
              });
            })();
          <\/script>
        `;
        const seed = { statData: {}, variables: {}, chatMessages: [], currentMessageId: 0, lastMessageId: 0, personaName: "旅人" };
        let triggered = false;
        const onMsg = (ev) => {
          const d = ev.data;
          if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
          if (d.type === "elaina_sandbox_ready") {
            iframe.contentWindow.postMessage(
              { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_visible_viewport", top: 0, height: 860, stageHeight: 860 },
              "*",
            );
            iframe.contentWindow.postMessage(
              { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_mount", html, seed, proxyAvailable: false, vendorBasePath: "/vendor" },
              "*",
            );
          } else if (d.type === "elaina_iframe_height") {
            heightHistory.push(d.height);
            iframe.style.height = `${Math.max(260, Math.min(16000, Math.ceil(d.height)))}px`;
          } else if (d.type === "elaina_sandbox_health" && !triggered) {
            triggered = true;
            const doc = iframe.contentDocument;
            const collapsedHealth = d.health;
            const beforeCount = heightHistory.length;
            doc.getElementById("isl-toggle").click();
            setTimeout(() => {
              const hostRect = doc.getElementById("island-host").getBoundingClientRect();
              const mapRect = doc.getElementById("isl-map").getBoundingClientRect();
              const expanded = {
                reportedHeight: heightHistory[heightHistory.length - 1] || 0,
                iframeHeight: parseInt(iframe.style.height, 10),
                updates: heightHistory.length - beforeCount,
                hostTop: Math.round(hostRect.top),
                hostBottom: Math.round(hostRect.bottom),
                mapHeight: Math.round(mapRect.height),
              };
              doc.getElementById("isl-toggle").click();
              setTimeout(() => {
                clearTimeout(timeout);
                window.removeEventListener("message", onMsg);
                resolveCase({
                  collapsedHealth,
                  expanded,
                  reCollapsedHeight: heightHistory[heightHistory.length - 1] || 0,
                  reCollapsedIframeHeight: parseInt(iframe.style.height, 10),
                });
              }, 350);
            }, 450);
          }
        };
        window.addEventListener("message", onMsg);
      }),
    { b: baseUrl },
  );

  assert.equal(case2.collapsedHealth.emptyRender, false, `Case 2 floating island must not report emptyRender: ${JSON.stringify(case2)}`);
  assert.ok(
    case2.expanded.reportedHeight >= 460 &&
      case2.expanded.hostBottom <= case2.expanded.iframeHeight &&
      case2.expanded.mapHeight >= 320 &&
      case2.expanded.updates <= 6,
    `Case 2 expanded island must fit unclipped with zero loop: ${JSON.stringify(case2.expanded)}`,
  );
  assert.ok(
    case2.reCollapsedIframeHeight === 260,
    `Case 2 collapsed island must shrink back to dock minHeight 260px: ${JSON.stringify(case2)}`,
  );
  console.log("PASS  Case 2: Floating draggable island + dvh rewrite + clean expand/collapse", case2.expanded);

  // Case 3: Async delayed Shadow DOM mount (empty at early 900ms, mounts at 1300ms -> auto-recovers health!)
  const case3 = await page.evaluate(
    ({ b }) =>
      new Promise((resolveCase, rejectCase) => {
        const id = "bento_async_shadow_case3";
        const timeout = setTimeout(() => rejectCase(new Error("Case 3 timeout")), 15000);
        const mount = document.getElementById("mount");
        mount.innerHTML = "";
        const iframe = document.createElement("iframe");
        iframe.style.cssText = "display:block;width:640px;height:180px;border:0;";
        iframe.src = `${b}/host.html?id=${id}&parentOrigin=${encodeURIComponent(b)}`;
        mount.appendChild(iframe);

        const healthEvents = [];
        const html = `
          <div id="async-slot"></div>
          <script>
            setTimeout(() => {
              const host = document.createElement("div");
              host.id = "shadow-dock";
              host.style.cssText = "position:fixed;left:12px;right:12px;bottom:12px;";
              const sr = host.attachShadow({ mode: "open" });
              sr.innerHTML = '<div style="height:64px;background:#1d1a2c;color:#fff;padding:12px"><button type="button">异步状态栏已就绪</button></div>';
              document.body.appendChild(host);
            }, 1250);
          <\/script>
        `;
        const seed = { statData: {}, variables: {}, chatMessages: [], currentMessageId: 0, lastMessageId: 0, personaName: "旅人" };
        const onMsg = (ev) => {
          const d = ev.data;
          if (!d || d.channel !== "elaina_sandbox_v1" || d.instanceId !== id) return;
          if (d.type === "elaina_sandbox_ready") {
            iframe.contentWindow.postMessage(
              { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_visible_viewport", top: 0, height: 860, stageHeight: 860 },
              "*",
            );
            iframe.contentWindow.postMessage(
              { channel: "elaina_sandbox_v1", instanceId: id, type: "elaina_sandbox_mount", html, seed, proxyAvailable: false, vendorBasePath: "/vendor" },
              "*",
            );
          } else if (d.type === "elaina_sandbox_health") {
            healthEvents.push(d.health);
            if (healthEvents.length >= 2 && d.health.emptyRender === false) {
              clearTimeout(timeout);
              window.removeEventListener("message", onMsg);
              resolveCase({ healthEvents });
            }
          }
        };
        window.addEventListener("message", onMsg);
      }),
    { b: baseUrl },
  );

  assert.equal(case3.healthEvents[0].emptyRender, true, "Case 3 early probe before async mount should observe emptyRender=true");
  assert.equal(case3.healthEvents[case3.healthEvents.length - 1].emptyRender, false, `Case 3 must auto-recover health when async Shadow DOM mounts: ${JSON.stringify(case3)}`);
  console.log("PASS  Case 3: Async delayed Shadow DOM mount auto-recovers health immediately", case3.healthEvents);

  console.log("All synthetic Bento/Map sandbox browser regressions passed!");
} finally {
  if (browser) await browser.close();
  server.close();
}
