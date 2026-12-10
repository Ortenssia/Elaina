import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const theaterApiPath = join(webRoot, "src", "Service", "theaterApi.ts");
const theaterRichTextPath = join(webRoot, "src", "UI", "Theater", "theaterRichText.ts");
const theaterHtmlWidgetPath = join(webRoot, "src", "UI", "Theater", "TheaterHtmlWidget.tsx");
const theaterWindowPath = join(webRoot, "src", "UI", "Theater", "TheaterWindow.tsx");
const backdropStagePath = join(webRoot, "src", "UI", "Theater", "BackdropStage.tsx");
const grimoireRendererPath = join(webRoot, "src", "UI", "Theater", "renderers", "GrimoirePageRenderer.tsx");
const tavernCompatRendererPath = join(webRoot, "src", "UI", "Theater", "renderers", "TavernCompatRenderer.tsx");
const tavernCompatPipelinePath = join(webRoot, "src", "UI", "Theater", "renderers", "tavernCompatPipeline.ts");

const tempDir = mkdtempSync(join(tmpdir(), "elaina-theater-stage-check-"));
try {
  // Stub commandBus so theaterApi helpers execute purely in Node without Tauri runtime.
  writeFileSync(
    join(tempDir, "commandBus.mjs"),
    "export const commandBus = {};\n",
    "utf8",
  );
  const transpiled = ts.transpileModule(readFileSync(theaterApiPath, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText.replace('from "./commandBus"', 'from "./commandBus.mjs"');
  const outApiPath = join(tempDir, "theaterApi.mjs");
  writeFileSync(outApiPath, transpiled, "utf8");

  const api = await import(`${pathToFileURL(outApiPath).href}?t=${Date.now()}`);

  // 1. Expression sprite lookup & alias resolution
  const card = {
    avatarPath: "avatars/amnesia.png",
    expressionSprites: {
      neutral: "assets/neutral.png",
      happy: "assets/happy.png",
      shy: "assets/shy.png",
    },
  };
  assert.equal(api.resolveCardExpressionSprite(card, "happy"), "assets/happy.png");
  assert.equal(api.resolveCardExpressionSprite(card, "embarrassed"), "assets/shy.png");
  assert.equal(api.resolveCardExpressionSprite(card, "surprised"), "assets/neutral.png");
  assert.equal(
    api.resolveCardExpressionSprite({ avatarPath: "avatars/solo.png", expressionSprites: {} }, "angry"),
    "avatars/solo.png",
  );

  // 2. Weather inference
  assert.equal(api.inferTheaterWeather("cold_moonlight", "snow_wind", "snowy_street"), "snow");
  assert.equal(api.inferTheaterWeather("rain_night", "soft_rain", "harbor"), "rain");
  assert.equal(api.inferTheaterWeather("warm_fireplace", "crackling_hearth", "inn"), "embers");
  assert.equal(api.inferTheaterWeather("soft_morning", "gentle_breeze", "sakura_hill"), "sakura");
  assert.equal(api.inferTheaterWeather("warm_dusk", "gentle_ambient", "opening_scene"), "dust");
  assert.equal(api.inferTheaterWeather("neutral_indoor", "gentle_ambient", "parlor"), "none");

  // 3. Emotion -> Mascot mood & Camera -> Stage cue mappings + Narrator detection
  assert.equal(api.mapTheaterEmotionToMascotMood("shy"), "Embarrassed");
  assert.equal(api.mapTheaterEmotionToMascotMood("teasing"), "Teasing");
  assert.equal(api.mapTheaterCameraToStageCue("close_up"), "close_up");
  assert.equal(api.mapTheaterCameraToStageCue("focus_speaker"), "focus_speaker");
  assert.equal(api.mapTheaterCameraToStageCue("wide"), "wide");
  assert.equal(api.isTheaterNarratorSpeaker("旁白"), true);
  assert.equal(api.isTheaterNarratorSpeaker("Narrator"), true);
  assert.equal(api.isTheaterNarratorSpeaker("伊蕾娜"), false);

  // 4. Structural invariants on BackdropStage & TheaterWindow
  const backdropSrc = readFileSync(backdropStagePath, "utf8");
  assert.match(backdropSrc, /preload\s*\.\s*decode\(\)/, "BackdropStage must pre-decode images before cross-fade");
  assert.match(backdropSrc, /fadingPrevSrc/, "BackdropStage must keep dual-buffer previous backdrop");

  const windowSrc = readFileSync(theaterWindowPath, "utf8");
  assert.ok(!/\binvoke\s*(?:<|\()/.test(windowSrc), "TheaterWindow must route IPC through commandBus");
  assert.match(windowSrc, /syncRender=\{false\}/, "Embedded MascotCanvas must set syncRender={false}");
  assert.match(windowSrc, /layered_rig/, "TheaterWindow must render layered_rig");
  assert.match(windowSrc, /portrait_sprites/, "TheaterWindow must render portrait_sprites");
  assert.match(windowSrc, /listenObjectEvents\(/, "TheaterWindow must listen to streaming theater object-event deltas via eventBus");

  // 5. Executable display regex pipeline, parchment foldables, banners & truncated protocol guard
  const richTranspiled = ts.transpileModule(readFileSync(theaterRichTextPath, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText;
  const outRichPath = join(tempDir, "theaterRichText.mjs");
  writeFileSync(outRichPath, richTranspiled, "utf8");
  const rich = await import(`${pathToFileURL(outRichPath).href}?t=${Date.now()}`);

  const presetDisplayScripts = [
    {
      id: "rx_time",
      name: "Story Time Badge",
      enabled: true,
      markdownOnly: true,
      promptOnly: false,
      placement: ["ai_output"],
      findRegex: "/<demo_time>\\s*([^<>\\r\\n]+?)\\s*<\\/demo_time>/gi",
      replaceString: '\n\n<div class="demo-time-badge"><span>TIME</span><span>$1</span></div>\n\n',
    },
    {
      id: "rx_brief",
      name: "Fold Plan Brief",
      enabled: true,
      markdownOnly: true,
      promptOnly: false,
      placement: ["ai_output"],
      findRegex: "/(?<!['\"`])<demo_plan>([\\s\\S]*?)<\\/demo_plan>/gi",
      replaceString:
        '\n\n<details class="demo-fold"><summary><span>BRIEF</span><span>创作简报</span></summary><div>$1</div></details>\n\n',
    },
    {
      id: "rx_choices",
      name: "Interactive Choices Widget",
      enabled: true,
      markdownOnly: true,
      promptOnly: false,
      placement: ["ai_output"],
      findRegex: "/<demo_choices>[\\s\\S]*?<\\/demo_choices>/gi",
      replaceString: "\n```html\n<!doctype html><html><body><script>void 0;</script></body></html>\n```\n",
    },
  ];

  const sampleOutput = [
    "<demo_plan>在港湾石阶相遇，风声渐起。</demo_plan>",
    "<demo_time>星历412年秋分 18:47</demo_time>",
    "海风拂过港湾灯塔，提灯的旅人停下脚步。",
    "<demo_choices>1. 问候 2. 沉默</demo_choices>",
    "<demo_hub>",
    '{"version":1,"scene":"harbor","npc":[{"id":"aria","name":"艾莉',
    "",
    "Upstream response truncated.",
  ].join("\n");

  const extracted = rich.extractTheaterStatusBlocks(sampleOutput, "auto", true, presetDisplayScripts);
  assert.ok(!extracted.prose.includes("<demo_plan>"), "preset foldable tag must not leak into prose");
  assert.ok(!extracted.prose.includes("<demo_time>"), "preset banner tag must not leak into prose");
  assert.ok(!extracted.prose.includes("<demo_choices>"), "full HTML widget tag must be stripped from prose");
  assert.ok(!extracted.prose.includes("<demo_hub>"), "unclosed truncated protocol tag must not leak into prose");
  assert.ok(extracted.prose.includes("海风拂过港湾灯塔"), "narrative prose must remain intact");
  assert.equal(extracted.inlineBannerBlocks?.length, 1);
  assert.equal(extracted.inlineBannerBlocks?.[0].label, "TIME");
  assert.equal(extracted.inlineBannerBlocks?.[0].text, "星历412年秋分 18:47");
  assert.equal(extracted.inlineFoldBlocks?.length, 2);
  assert.match(extracted.inlineFoldBlocks?.[0].summary ?? "", /创作简报/);
  assert.match(extracted.inlineFoldBlocks?.[0].body ?? "", /在港湾石阶相遇/);
  assert.equal(extracted.inlineFoldBlocks?.[1].isTruncated, true);
  assert.match(extracted.inlineFoldBlocks?.[1].summary ?? "", /demo_hub/);

  // 6. Phase 39 regressions: empty <details> status shell cleanup + closed JSON protocol block + jQuery .load shim
  const wrappedStatusSample = [
    "夜风穿过长廊。",
    "",
    "<details><summary>📊 旅途状态栏</summary>",
    "",
    "```",
    "【时间地点】",
    "  时间: 早晨 07:10",
    "  地点: 钟楼广场",
    "【核心数据】",
    "  体力: 85/100",
    "  魔力: 60/100",
    "```",
    "</details>",
  ].join("\n");
  const wrappedExtracted = rich.extractTheaterStatusBlocks(wrappedStatusSample, "auto", true);
  assert.ok(wrappedExtracted.statusBlocks.length >= 2, "inner fenced status blocks must still be extracted");
  assert.equal(
    wrappedExtracted.inlineFoldBlocks?.length ?? 0,
    0,
    "empty <details> shell left after status extraction must be discarded",
  );
  assert.ok(!wrappedExtracted.prose.includes("<details"), "no raw <details> shell may remain");

  const closedHubSample = [
    "钟声敲响七下。",
    "<demo_hub>",
    JSON.stringify({
      version: 1,
      time: "星历412年 19:10",
      characters: [{ id: "aria", name: "艾莉", mood: "平静", favor: 68 }],
    }),
    "</demo_hub>",
  ].join("\n");
  const fallbackHubRegex = [
    {
      id: "rx_hub_fallback",
      name: "Hide Hub Fallback",
      enabled: true,
      markdownOnly: true,
      promptOnly: false,
      placement: ["ai_output"],
      findRegex: "/<demo_hub>[\\s\\S]*?<\\/demo_hub>/gi",
      replaceString: "<details><summary>加载提示</summary><p>独立面板尚未挂载</p></details>",
    },
  ];
  const hubExtracted = rich.extractTheaterStatusBlocks(closedHubSample, "auto", true, fallbackHubRegex);
  assert.equal(hubExtracted.inlineFoldBlocks?.length, 1);
  assert.match(hubExtracted.inlineFoldBlocks?.[0].summary ?? "", /人物关系与动态（1 项）/);
  assert.match(hubExtracted.inlineFoldBlocks?.[0].body ?? "", /◆ 艾莉/);
  assert.match(hubExtracted.inlineFoldBlocks?.[0].body ?? "", /favor：68/);
  assert.ok(!(hubExtracted.inlineFoldBlocks?.[0].body ?? "").includes("独立面板尚未挂载"));

  const htmlWidgetSrc = readFileSync(theaterHtmlWidgetPath, "utf8");
  assert.ok(!/function\s+buildSandboxedSrcDoc\b/.test(htmlWidgetSrc) && !/\bsrcDoc=/.test(htmlWidgetSrc), "TheaterHtmlWidget must retire legacy inline buildSandboxedSrcDoc/srcDoc template");
  assert.match(htmlWidgetSrc, /resolveSandboxHostUrl/, "TheaterHtmlWidget must mount isolated elaina-sandbox host URL");
  assert.match(htmlWidgetSrc, /validateSandboxMessageEvent/, "TheaterHtmlWidget must validate incoming sandbox messages against origin & RPC whitelist");
  assert.match(htmlWidgetSrc, /isMvuVariableUpdateDebugRegex/, "TheaterHtmlWidget must filter MVU raw variable-update debug boxes");
  // 7. Stage 1 Dual-Pipeline Render Decoupling: deterministic Auto detection, TavernCompat pipeline & zero-iframe Grimoire
  const plainCard = {
    firstMes: "雨声落在青石阶上，旅人收起了伞。",
    alternateGreetings: [],
    regexScripts: [],
  };
  assert.equal(
    api.resolveTheaterRenderPipeline({ preferredMode: "auto", card: plainCard, turnRawOutput: plainCard.firstMes }),
    "grimoire",
    "plain-text card must auto-route to Grimoire",
  );

  const mvuOnlyCard = {
    firstMes: "晨雾散去。<UpdateVariable><JSONPatch>[]</JSONPatch></UpdateVariable>",
    alternateGreetings: [],
    regexScripts: [
      {
        id: "mvu_dbg",
        name: "[美化]完整变量更新",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<UpdateVariable>[\\s\\S]*?<\\/UpdateVariable>/gi",
        replaceString: "<div class=\"debug\"><style>.debug{color:red}</style>$1</div>",
      },
    ],
  };
  assert.equal(
    api.resolveTheaterRenderPipeline({ preferredMode: "auto", card: mvuOnlyCard, turnRawOutput: mvuOnlyCard.firstMes }),
    "grimoire",
    "MVU-only card with raw UpdateVariable debug regex must still auto-route to Grimoire",
  );

  const lightFrontendCard = {
    firstMes: "欢迎来到魔导酒馆。\n```html\n<style>.btn{color:#fff}</style><div class=\"panel\"><button>开始</button></div>\n```",
    alternateGreetings: [],
    regexScripts: [],
  };
  assert.equal(
    api.resolveTheaterRenderPipeline({
      preferredMode: "auto",
      card: lightFrontendCard,
      turnRawOutput: lightFrontendCard.firstMes,
    }),
    "tavern_compat",
    "light-frontend card with fenced HTML/CSS block must auto-route to TavernCompat",
  );
  assert.equal(
    api.resolveTheaterRenderPipeline({
      preferredMode: "grimoire",
      card: lightFrontendCard,
      turnRawOutput: lightFrontendCard.firstMes,
    }),
    "grimoire",
    "explicit Grimoire preference must override Auto detection",
  );
  assert.equal(
    api.resolveTheaterRenderPipeline({
      preferredMode: "tavern_compat",
      card: plainCard,
      turnRawOutput: plainCard.firstMes,
    }),
    "tavern_compat",
    "explicit TavernCompat preference must override Auto detection",
  );

  // Execute pure TavernCompat pipeline helper directly in Node
  const pipelineTranspiled = ts
    .transpileModule(readFileSync(tavernCompatPipelinePath, "utf8"), {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
      },
    })
    .outputText.replace('from "../theaterRichText"', 'from "./theaterRichText.mjs"');
  const outPipelinePath = join(tempDir, "tavernCompatPipeline.mjs");
  writeFileSync(outPipelinePath, pipelineTranspiled, "utf8");
  const tavernPipeline = await import(`${pathToFileURL(outPipelinePath).href}?t=${Date.now()}`);

  const compatSample = [
    "<thinking>先铺垫氛围</thinking>",
    "【时间地点】\n  时间: 夜晚 21:00\n  地点: 港口酒馆",
    "海浪拍打着栈桥。",
    "<UpdateVariable><JSONPatch>[{\"op\":\"replace\",\"path\":\"/hp\",\"value\":90}]</JSONPatch></UpdateVariable>",
    "<demo_choices>1. 进门 2. 离开</demo_choices>",
  ].join("\n");
  const compatResult = tavernPipeline.prepareTavernCompatPageContent({
    rawSource: compatSample,
    scripts: [
      ...presetDisplayScripts.filter((s) => s.id === "rx_choices"),
      {
        id: "rx_status_panel",
        name: "卡内状态栏",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<StatusPlaceHolderImpl\\s*\\/?>/gi",
        replaceString: "<div class=\"st-panel\"><style>.st-panel{padding:8px}</style>HP</div>",
      },
    ],
    statData: { hp: 90 },
  });
  assert.equal(compatResult.thinkingText, "先铺垫氛围", "TavernCompat must split thinking blocks cleanly");
  assert.ok(
    compatResult.prose.includes("【时间地点】") && compatResult.prose.includes("海浪拍打着栈桥"),
    "TavernCompat must NOT run heuristic status-panel disassembly on prose",
  );
  assert.ok(
    !compatResult.prose.includes("<UpdateVariable>"),
    "TavernCompat must strip raw MVU UpdateVariable protocol markup",
  );
  assert.equal(compatResult.inlineWidgets.length, 1, "TavernCompat must extract inline HTML widget");
  assert.equal(compatResult.statusWidgets.length, 1, "TavernCompat must synthesize StatusPlaceHolderImpl widget when statData exists");

  // Structural invariants for GrimoirePageRenderer, TavernCompatRenderer, and TheaterWindow dual-pipeline toggle
  const grimoireSrc = readFileSync(grimoireRendererPath, "utf8");
  assert.ok(!/TheaterHtmlWidget/.test(grimoireSrc), "GrimoirePageRenderer must not import or mount TheaterHtmlWidget");
  assert.ok(!/<iframe\b/i.test(grimoireSrc), "GrimoirePageRenderer must mount zero iframes");

  const tavernSrc = readFileSync(tavernCompatRendererPath, "utf8");
  assert.match(tavernSrc, /if\s*\(\s*isLiveStreamingTurn/, "TavernCompatRenderer must bypass regex/sandbox rendering during live streaming");
  assert.ok(!/extractTheaterStatusBlocks\s*\(/.test(tavernSrc), "TavernCompatRenderer must not call extractTheaterStatusBlocks heuristic disassembly");

  assert.match(windowSrc, /GrimoirePageRenderer/, "TheaterWindow must delegate Grimoire mode to GrimoirePageRenderer");
  assert.match(windowSrc, /TavernCompatRenderer/, "TheaterWindow must delegate TavernCompat mode to TavernCompatRenderer");
  assert.match(windowSrc, /书卷视图/, "TheaterWindow header must expose 书卷视图 toggle");
  assert.match(windowSrc, /酒馆原版/, "TheaterWindow header must expose 酒馆原版 toggle");
  // 8. MVU status dossier visual-width classification (prevent CJK badge overlap & crushed keys)
  const mvuBlocks = rich.convertStatDataToStatusBlocks({
    当前时间: "2026年7月13日 上午",
    当前地点: "圣玛丽亚学园",
    角色档案: {
      清水真纪: {
        身份: "班主任",
        穿着: "米白色职业套装·银边眼镜·低发髻",
        羁绊: 15,
      },
    },
  });
  const overview = mvuBlocks.find((b) => b.title === "状态总览");
  const charArchive = mvuBlocks.find((b) => b.title === "角色档案");
  assert.equal(
    overview?.fields.find((f) => f.key === "当前时间")?.kind,
    "text",
    "Wide date string must classify as full-width text row instead of compact badge",
  );
  assert.equal(
    charArchive?.fields.find((f) => f.key.includes("穿着"))?.kind,
    "text",
    "Long CJK outfit description must classify as full-width text row to prevent badge overlap",
  );
  assert.equal(
    charArchive?.fields.find((f) => f.key.includes("身份"))?.kind,
    "badge",
    "Short CJK label like 班主任 remains a compact badge",
  );

  console.log("Theater Tavern compatibility & dynamic stage checks passed.");
} finally {
  rmSync(tempDir, { recursive: true, force: true });
}
