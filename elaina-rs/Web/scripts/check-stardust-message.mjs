import { readFileSync, readdirSync, writeFileSync, mkdtempSync, existsSync, rmSync } from "node:fs";
import { resolve, join, sep, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { build } from "vite";

// Execute the actual Markdown/math/code component and browser controls.
// Only the OS clipboard boundary is deterministic.
const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "elaina-stardust-message-"));
const profile = mkdtempSync(join(tmpdir(), "elaina-stardust-message-browser-"));
const source = (file) => JSON.stringify(join(web, "src", file).replaceAll("\\", "/"));
const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === "win32"
  ? join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe") : "chromium");
const assets = join(web, "dist/assets");
const cssName = readFileSync(join(web, "dist/index.html"), "utf8").match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)?.[1];
if (!cssName) throw new Error("Build the production Web CSS before running the rendered message test");
const cssNames = [cssName, ...readdirSync(assets).filter((name) => name.endsWith(".css") && name !== cssName).sort()];
const css = cssNames.map((name) => readFileSync(join(assets, name), "utf8")).join("\n");
writeFileSync(join(fixture, "index.html"), `<html><head><meta charset="utf-8"><link rel="stylesheet" href="/production.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>`);
writeFileSync(join(fixture, "entry.tsx"), `
import React,{useState}from'react';import{createRoot}from'react-dom/client';
import StardustMessage from ${source("UI/StardustMessage.tsx")};
import {DEFAULT_STARDUST_CHAT_DISPLAY} from ${source("Service/stardustWorkspaceTypes.ts")};
const assert=(value,message)=>{if(!value)throw Error(message)},pause=()=>new Promise(resolve=>setTimeout(resolve,20));
const wait=async(check,message='condition timeout')=>{for(let i=0;i<100;i++){if(check())return;await pause()}throw Error(message)};
const backtick=String.fromCharCode(96),code='const greeting = "<tag>";'+String.fromCharCode(10)+'console.log(greeting);';
const text=['# Heading','', '**strong** and *emphasis* with '+backtick+'inline'+backtick+'.','', '- [x] complete','- remaining','', '> quoted text','', '| Name | Value |','| --- | --- |','| sample | 42 |','', backtick.repeat(3)+'javascript',code,backtick.repeat(3),'', 'Inline $x^2+y^2$','', '$$','\\\\int_0^1 x^2\\\\,dx','$$','', '[safe](https://example.com/path) [blocked](javascript:alert(1))','', '![image](https://example.com/image.png)','', '<img src="invalid" onerror="window.unsafeHtmlRan=true">','<script>window.unsafeHtmlRan=true</script>'].join(String.fromCharCode(10));
let clipboard=[],clipboardFails=false;Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async value=>{if(clipboardFails)throw Error('clipboard denied');clipboard.push(value)}}});
function Fixture(){const[display,setDisplay]=useState(DEFAULT_STARDUST_CHAT_DISPLAY);window.changeDisplay=update=>setDisplay(previous=>({...previous,...update}));return <main style={{width:520,margin:20}}><StardustMessage text={text} display={display}/></main>}
createRoot(document.getElementById('root')).render(<Fixture/>);
const root=()=>document.querySelector('[data-stardust-message-format]'),checks=[];
(async()=>{
 await wait(()=>root()?.querySelector('h1')?.textContent==='Heading');
 assert(root().querySelector('strong')?.textContent==='strong'&&root().querySelector('em')?.textContent==='emphasis','Markdown emphasis lost');
 assert(root().querySelector('blockquote')?.textContent.includes('quoted text')&&root().querySelector('table')?.textContent.includes('sample'),'GFM quote/table missing');
 assert(root().querySelector('input[type=checkbox]')?.checked===true,'task list checkbox missing');
 assert(root().querySelectorAll('.katex').length>=2&&root().querySelector('.katex-display'),'actual inline/block math missing');
 assert(!root().querySelector('script')&&!root().querySelector('img')&&!window.unsafeHtmlRan,'raw HTML or image executed');
 assert(!Array.from(root().querySelectorAll('a')).some(link=>link.href.startsWith('javascript:')),'unsafe URL retained');
 const safe=Array.from(root().querySelectorAll('a')).find(link=>link.textContent==='safe');assert(safe?.href==='https://example.com/path'&&safe.rel.includes('noopener'),'safe link isolation lost');
 const block=root().querySelector('.stardust-code-block'),pre=block?.querySelector('pre');assert(block&&block.textContent.includes('<tag>')&&block.querySelector('.hljs-keyword'),'actual highlighted fenced code missing');
 assert(getComputedStyle(pre).whiteSpace==='pre'&&!block.querySelector('.stardust-code-number'),'default code wrap/number preference ignored');
 block.querySelector('button').click();await wait(()=>clipboard.length===1&&block.textContent.includes('已复制代码'));assert(clipboard[0]===code,'copy included line numbers/toolbar or escaped code');
 checks.push('actual Markdown heading/emphasis/task-list/table/blockquote DOM','actual inline and block KaTeX rendering','raw HTML/scripts/images and javascript URLs cannot execute','safe links open with explicit isolation','actual fenced syntax tokens and original code clipboard payload');
 window.changeDisplay({fontSize:20,lineHeight:2,fontFamily:'mono',codeWrap:true,codeLineNumbers:true});await wait(()=>root().querySelector('.stardust-code-block')?.dataset.codeWrap==='true');
 assert(getComputedStyle(root()).fontSize==='20px'&&getComputedStyle(root()).lineHeight==='40px'&&getComputedStyle(root()).fontFamily.includes('monospace'),'font/spacing preference not rendered');
 assert(getComputedStyle(root().querySelector('pre')).whiteSpace==='pre-wrap'&&Array.from(root().querySelectorAll('.stardust-code-number')).map(n=>n.textContent).join(',')==='1,2','code wrap/line numbers not rendered');
 clipboardFails=true;root().querySelector('.stardust-code-toolbar button').click();await wait(()=>root().textContent.includes('复制失败'));assert(clipboard.length===1,'failed clipboard reported copied effect');
 window.changeDisplay({codeHighlight:false,mathEnabled:false});await wait(()=>!root().querySelector('.hljs-keyword')&&!root().querySelector('.katex'));assert(root().textContent.includes('$x^2+y^2$'),'disabled math removed literal expression');
 window.changeDisplay({renderMode:'plain',fontFamily:'serif'});await wait(()=>root()?.dataset.stardustMessageFormat==='plain');assert(root().textContent===text&&!root().querySelector('h1')&&!root().querySelector('a')&&!root().querySelector('.stardust-code-block'),'plain mode did not preserve literal content');assert(getComputedStyle(root()).whiteSpace==='pre-wrap'&&getComputedStyle(root()).fontFamily.includes('serif'),'plain layout/font not rendered');
 window.changeDisplay({renderMode:'markdown',mathEnabled:true,codeHighlight:true});await wait(()=>root()?.querySelector('h1')&&root().querySelector('.katex')&&root().querySelector('.hljs-keyword'));assert(!window.unsafeHtmlRan,'mode switch executed raw HTML');
 checks.push('font size/line spacing/font family affect computed browser styles','code wrap/line numbers update actual DOM and style','clipboard failure remains truthful','math/highlight toggles retain literals and remove transforms','plain text keeps exact original content without HTML links','Markdown preference restores formatting without raw HTML execution');
 const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:true,checks,clipboardCalls:clipboard.length});document.body.append(evidence);
})().catch(error=>{const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:false,error:String(error),checks,body:document.body.textContent.slice(-900)});document.body.append(evidence)});
`);
let server;
try {
  const out = join(fixture, "dist");
  await build({ root: fixture, configFile: join(web, "vite.config.ts"), logLevel: "warn",
    build: { outDir: out, emptyOutDir: true, rollupOptions: { input: { index: join(fixture, "index.html") } } } });
  server = createServer((req, res) => {
    const url = new URL(req.url, "http://localhost");
    if (url.pathname === "/production.css") { res.setHeader("Content-Type", "text/css"); return res.end(css); }
    const file = resolve(out, "." + (url.pathname === "/" ? "/index.html" : url.pathname));
    if (!file.startsWith(out + sep) || !existsSync(file)) { res.writeHead(404); return res.end(); }
    res.setHeader("Content-Type", file.endsWith(".js") ? "application/javascript" : file.endsWith(".css") ? "text/css" : "text/html");
    res.end(readFileSync(file));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  let output = "", errors = "";
  await new Promise((done, fail) => {
    const child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-background-networking", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1", "--user-data-dir=" + profile,
      "--virtual-time-budget=10000", "--window-size=1280,1000", "--dump-dom", `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", (bytes) => output += bytes); child.stderr.on("data", (bytes) => errors += bytes);
    child.on("error", fail);
    const timer = setTimeout(() => { child.kill(); fail(new Error("Rendered message browser timeout")); }, 45000);
    child.on("close", (code) => { clearTimeout(timer); code === 0 ? done() : fail(new Error(`Browser exit ${code}`)); });
  });
  const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
  if (!match) throw new Error("No rendered message evidence: " + errors.slice(-1200));
  const result = JSON.parse(match[1].replaceAll("&amp;", "&").replaceAll("&quot;", '"').replaceAll("&gt;", ">").replaceAll("&lt;", "<"));
  console.log(JSON.stringify({ ...result, productionCss: cssName, productionStyles: cssNames }, null, 2));
  if (!result.passed) throw new Error(result.error);
} finally {
  if (server) await new Promise((done) => server.close(done));
  for (const dir of [fixture, profile]) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
