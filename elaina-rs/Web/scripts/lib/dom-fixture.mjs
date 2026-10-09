import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { dirname, join, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { build } from "vite";

const web = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

/** Run a prepared fixture and remove it and its browser profile on completion. */
export async function runDomFixture(fixture, { stylesheet, browserArgs, timeoutMs = 45000 }) {
  let server;
  let profile;
  try {
    const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === "win32"
      ? join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe") : "chromium");
    profile = mkdtempSync(join(tmpdir(), "elaina-dom-browser-"));
    const out = join(fixture, "dist");
    await build({
      root: fixture,
      configFile: join(web, "vite.config.ts"),
      logLevel: "warn",
      build: { outDir: out, emptyOutDir: true, rollupOptions: { input: { index: join(fixture, "index.html") } } },
    });
    server = createServer((req, res) => {
      const url = new URL(req.url, "http://localhost");
      if (url.pathname === stylesheet.path) {
        res.setHeader("Content-Type", "text/css");
        return res.end(stylesheet.content);
      }
      const file = resolve(out, "." + (url.pathname === "/" ? "/index.html" : url.pathname));
      if (!file.startsWith(out + sep) || !existsSync(file)) {
        res.writeHead(404);
        return res.end();
      }
      res.setHeader("Content-Type", file.endsWith(".js") ? "application/javascript" : file.endsWith(".css") ? "text/css" : "text/html");
      res.end(readFileSync(file));
    });
    await new Promise((done, fail) => {
      server.once("error", fail);
      server.listen(0, "127.0.0.1", () => {
        server.off("error", fail);
        done();
      });
    });
    let output = "", errors = "";
    await new Promise((done, fail) => {
      const child = spawn(browser, [
        "--headless=new", "--disable-gpu", "--no-first-run", "--disable-background-networking",
        "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1", "--user-data-dir=" + profile,
        ...browserArgs, "--dump-dom", `http://127.0.0.1:${server.address().port}/`,
      ], { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
      child.stdout.on("data", (bytes) => output += bytes);
      child.stderr.on("data", (bytes) => errors += bytes);
      let failure;
      let graceTimer;
      const finish = (error) => {
        clearTimeout(timer);
        clearTimeout(graceTimer);
        if (error) {
          child.stdout.destroy();
          child.stderr.destroy();
          child.unref();
          fail(error);
        } else {
          done();
        }
      };
      const timer = setTimeout(() => {
        failure = new Error("Browser timeout");
        graceTimer = setTimeout(() => {
          try {
            child.kill("SIGKILL");
          } catch {}
          finish(failure);
        }, 1000);
        try {
          child.kill();
        } catch {
          finish(failure);
        }
      }, timeoutMs);
      child.once("error", (error) => {
        finish(failure ?? error);
      });
      child.once("close", (code) => {
        if (failure) finish(failure);
        else if (code === 0) finish();
        else finish(new Error(`Browser exit ${code}`));
      });
    });
    const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
    if (!match) throw new Error("No browser evidence: " + errors.slice(-1200));
    return JSON.parse(match[1].replaceAll("&amp;", "&").replaceAll("&quot;", '"').replaceAll("&gt;", ">").replaceAll("&lt;", "<"));
  } finally {
    if (server) await new Promise((done) => server.close(done)).catch(() => {});
    for (const dir of [fixture, profile]) {
      if (!dir) continue;
      try {
        rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
      } catch {}
    }
  }
}
