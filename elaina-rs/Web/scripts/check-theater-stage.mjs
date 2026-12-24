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
  const leftFolioSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterLeftFolio.tsx"), "utf8");
  const eventStreamSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterEventStream.ts"), "utf8");
  const manuscriptStageSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterManuscriptStage.tsx"), "utf8");
  const topBarSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterTopBar.tsx"), "utf8");
  const stageOverlaysSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterStageOverlays.tsx"), "utf8");
  const contextMenusSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterContextMenus.ts"), "utf8");
  const statusDockSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterStatusDockWing.tsx"), "utf8");
  const quillComposerSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterQuillComposer.tsx"), "utf8");
  const composerToolbarSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterComposerToolbar.tsx"), "utf8");
  for (const [label, src] of [
    ["TheaterWindow", windowSrc],
    ["TheaterLeftFolio", leftFolioSrc],
    ["useTheaterEventStream", eventStreamSrc],
    ["TheaterManuscriptStage", manuscriptStageSrc],
    ["TheaterTopBar", topBarSrc],
    ["TheaterStageOverlays", stageOverlaysSrc],
    ["useTheaterContextMenus", contextMenusSrc],
    ["TheaterStatusDockWing", statusDockSrc],
    ["TheaterQuillComposer", quillComposerSrc],
    ["TheaterComposerToolbar", composerToolbarSrc],
  ]) {
    assert.ok(!/\binvoke\s*(?:<|\()/.test(src), `${label} must route IPC through commandBus`);
  }
  assert.match(leftFolioSrc, /syncRender=\{false\}/, "Embedded MascotCanvas must set syncRender={false}");
  assert.match(leftFolioSrc, /layered_rig/, "TheaterLeftFolio must render layered_rig");
  assert.match(leftFolioSrc, /portrait_sprites/, "TheaterLeftFolio must render portrait_sprites");
  assert.match(eventStreamSrc, /listenObjectEvents\(/, "useTheaterEventStream must listen to streaming theater object-event deltas via eventBus");
  assert.match(windowSrc, /useTheaterEventStream\(/, "TheaterWindow must wire useTheaterEventStream");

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

  assert.match(manuscriptStageSrc, /GrimoirePageRenderer/, "TheaterManuscriptStage must delegate Grimoire mode to GrimoirePageRenderer");
  assert.match(manuscriptStageSrc, /TavernCompatRenderer/, "TheaterManuscriptStage must delegate TavernCompat mode to TavernCompatRenderer");
  assert.match(windowSrc, /TheaterManuscriptStage/, "TheaterWindow must mount TheaterManuscriptStage");
  assert.match(topBarSrc, /书卷视图/, "TheaterTopBar header must expose 书卷视图 toggle");
  assert.match(topBarSrc, /酒馆原版/, "TheaterTopBar header must expose 酒馆原版 toggle");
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

  // 9. SPreset isolated runtime host contract: isolated `elaina-sandbox` origin must grant `allow-same-origin`
  // so ES module scripts satisfy `CORP: same-origin` and postMessage carries the pinned sandbox origin.
  const presetHostSrc = readFileSync(
    join(webRoot, "src", "Service", "theaterPresetRuntimeHost.ts"),
    "utf8",
  );
  assert.match(
    presetHostSrc,
    /resolved\.isIsolatedOrigin\s*\?\s*"allow-scripts allow-same-origin"\s*:\s*"allow-scripts"/,
    "theaterPresetRuntimeHost must align sandbox attribute with isIsolatedOrigin",
  );
  assert.match(
    presetHostSrc,
    /this\.expectedOrigin\s*=\s*resolved\.isIsolatedOrigin\s*\?\s*resolved\.origin\s*:\s*"null"/,
    "theaterPresetRuntimeHost must align expectedOrigin with opaque-origin fallback",
  );

  // 10. Mismatched CJK dialogue quote pairs (`「...”`, `“...」`) must still classify as dialogue
  // without breaking balanced nested quotes (`「他说“好”就走了」`).
  const mismatchedRuns = rich.parseTheaterInlineRuns(
    "「是……房租也交到月底……”她低声道。\n“我说了「没事」然后……”他补充。\n「他说“好”就走了」",
  );
  const dialogueTexts = mismatchedRuns
    .filter((r) => r.semantic === "dialogue")
    .map((r) => r.text);
  assert.ok(
    dialogueTexts.some((t) => t.includes("房租也交到月底")),
    "Mismatched 「...” dialogue must still receive dialogue styling",
  );
  assert.ok(
    dialogueTexts.some((t) => t.includes("我说了「没事」然后")),
    "Mismatched “...」 dialogue with balanced inner 「」 must keep full span",
  );
  assert.ok(
    dialogueTexts.some((t) => t === "「他说“好”就走了」"),
    "Standard matched 「...」 containing nested “...” must remain intact",
  );
  assert.ok(
    mismatchedRuns.some((r) => r.semantic === "narration" && r.text.includes("她低声道")),
    "Trailing narration after mismatched quote must stay narration",
  );

  // 11. Desktop interaction invariants: selectable prose, no double-click edit hijack,
  // semantic context menu with Shift+Right-Click passthrough, selection popover, and Ctrl+F search.
  assert.ok(
    !/onDoubleClick/.test(grimoireSrc),
    "GrimoirePageRenderer must not hijack prose double-click word selection",
  );
  assert.ok(
    !/onDoubleClick/.test(tavernSrc),
    "TavernCompatRenderer must not hijack prose double-click word selection",
  );
  assert.match(stageOverlaysSrc, /TheaterSelectionPopover/, "TheaterStageOverlays must mount TheaterSelectionPopover");
  assert.match(stageOverlaysSrc, /TheaterContextMenu/, "TheaterStageOverlays must mount TheaterContextMenu");
  assert.match(windowSrc, /TheaterSessionSearchBar/, "TheaterWindow must mount TheaterSessionSearchBar");
  assert.match(stageOverlaysSrc, /TheaterShortcutsHelpModal/, "TheaterStageOverlays must mount TheaterShortcutsHelpModal");
  assert.match(stageOverlaysSrc, /TheaterChapterJumpModal/, "TheaterStageOverlays must mount TheaterChapterJumpModal");
  assert.match(stageOverlaysSrc, /TheaterDeleteChapterModal/, "TheaterStageOverlays must mount TheaterDeleteChapterModal");
  assert.match(contextMenusSrc, /if\s*\(\s*e\.shiftKey\s*\)\s*return;/, "useTheaterContextMenus must preserve Shift+Right-Click native passthrough");

  // 12. Preset narrative tag unification (`<think_nya>`, `<game>`, `<options>`, `<summary>`, `<comment>`)
  // and TavernCompat sandbox DOMContentLoaded replay + widget placement invariants.
  const catGodRaw = [
    "<think_nya>",
    "内部构思喵",
    "</think_nya><!-- </think> -->",
    "<game>",
    "夜色落在车窗上，少女挑眉问道：「报上你的名字。」",
    "</game>",
    "<options>",
    "<option>低声报上名字</option>",
    "<option>沉默着垂下视线</option>",
    "</options>",
    "<summary>新历120年傍晚，乘车返回公寓。</summary>",
    "<comment>接下来进入同居日常喵~</comment>",
  ].join("\n");
  const fakeCatGodRegexes = [
    {
      id: "cat_think",
      name: "思维链折叠",
      enabled: true,
      markdownOnly: true,
      promptOnly: false,
      placement: ["ai_output"],
      findRegex: "/<think_nya>([\\s\\S]*?)<\\/think_nya>/g",
      replaceString: "<html><body><script>window.addEventListener('DOMContentLoaded',()=>{})</script>$1</body></html>",
    },
    {
      id: "cat_panel",
      name: "前端综合面板",
      enabled: true,
      markdownOnly: true,
      promptOnly: false,
      placement: ["ai_output"],
      findRegex: "/(<options>[\\s\\S]*?<\\/comment>)/g",
      replaceString: "<html><body><template id='raw-data'>$1</template><script>window.addEventListener('DOMContentLoaded',()=>{})</script></body></html>",
    },
  ];
  const grimoireCat = rich.extractTheaterStatusBlocks(catGodRaw, "auto", false, fakeCatGodRegexes);
  assert.equal(grimoireCat.thinkingText, "内部构思喵", "Grimoire must route <think_nya> into top thinking bar before regex strip");
  assert.ok(grimoireCat.prose.includes("夜色落在车窗上"), "Grimoire must unwrap <game> prose cleanly");
  assert.ok(!/<\/?game|<\/?options|<\/?think_nya/i.test(grimoireCat.prose), "Grimoire prose must not leak raw preset tags");
  assert.deepEqual(
    grimoireCat.nativeSparks,
    ["低声报上名字", "沉默着垂下视线"],
    "Grimoire must harvest <options><option>...</option></options> into nativeSparks",
  );
  assert.ok(
    (grimoireCat.inlineFoldBlocks ?? []).some((f) => f.summary === "本幕小结" && f.body.includes("乘车返回公寓")),
    "Grimoire must fold standalone <summary> into parchment foldout",
  );
  assert.ok(
    (grimoireCat.inlineFoldBlocks ?? []).some((f) => f.summary === "作者附注" && f.body.includes("同居日常")),
    "Grimoire must fold <comment> into parchment foldout",
  );
  const tavernCat = tavernPipeline.prepareTavernCompatPageContent({
    rawSource: catGodRaw,
    scripts: fakeCatGodRegexes,
    statData: null,
  });
  assert.equal(tavernCat.thinkingText, "内部构思喵", "TavernCompat must route <think_nya> into top thinking bar");
  assert.ok(!tavernCat.prose.includes("<game>"), "TavernCompat prose must unwrap <game> tags");
  assert.equal(tavernCat.inlineWidgets.length, 1, "TavernCompat should mount only the after-prose options panel once <think_nya> is lifted");
  assert.equal(tavernCat.inlineWidgets[0].placement, "after_prose", "Options panel after prose must keep after_prose placement");

  const sandboxHostSrc = readFileSync(join(webRoot, "src", "Sandbox", "host.ts"), "utf8");
  assert.match(
    sandboxHostSrc,
    /document\.dispatchEvent\(new Event\("DOMContentLoaded"/,
    "Sandbox host must replay DOMContentLoaded after dynamically injecting widget scripts",
  );
  assert.match(
    sandboxHostSrc,
    /installVirtualParentDomShim/,
    "Sandbox host must install safe sandbox-local virtual send_textarea/send_but shim",
  );

  // 13. Light-frontend P0+P1 invariants: multi-match interleaved prose+widget blocks,
  // static HTML+CSS Shadow DOM classification, negative getChatMessages('-1'), and preset skin toggle.
  const multiLightRaw = [
    "手机屏幕亮了一下。",
    "<sms>林安：今晚早点回来。</sms>",
    "你正准备收起手机，屏幕又震动了一次。",
    "<sms>苏烟：顺路买杯奶茶。</sms>",
    "夜风从窗缝吹进来。",
  ].join("\n");
  const smsScript = {
    id: "rx_sms",
    name: "手机短信气泡",
    enabled: true,
    markdownOnly: true,
    promptOnly: false,
    placement: ["ai_output"],
    findRegex: "/<sms>([\\s\\S]*?)<\\/sms>/g",
    replaceString: "<style>.sms{padding:8px;border-radius:8px}</style><div class=\"sms\">$1</div>",
  };
  const multiPrepared = tavernPipeline.prepareTavernCompatPageContent({
    rawSource: multiLightRaw,
    scripts: [smsScript],
    statData: null,
  });
  assert.equal(multiPrepared.inlineWidgets.length, 2, "Global HTML regex must preserve ALL matches without dropping 2nd+ widgets");
  assert.equal(multiPrepared.inlineWidgets[0].isStaticLightHtml, true, "Pure HTML+CSS SMS bubble must classify as static Shadow DOM light-frontend");
  assert.equal(multiPrepared.inlineWidgets[1].isStaticLightHtml, true, "Second SMS bubble must also classify as static light-frontend");
  assert.deepEqual(
    multiPrepared.blocks.map((b) => b.kind),
    ["prose", "widget", "prose", "widget", "prose"],
    "Multi-match light-frontend blocks must interleave at exact original positions between prose paragraphs",
  );
  assert.ok(multiPrepared.inlineWidgets[0].html.includes("今晚早点回来"), "First SMS bubble content preserved");
  assert.ok(multiPrepared.inlineWidgets[1].html.includes("顺路买杯奶茶"), "Second SMS bubble content preserved");

  const bridgeSrc = readFileSync(join(webRoot, "src", "Sandbox", "tavernBridge.ts"), "utf8");
  assert.ok(
    bridgeSrc.includes("/^-?\\d+$/.test(trimmed)"),
    "tavernBridge getChatMessages must parse negative string index '-1' before range splitting",
  );
  assert.match(bridgeSrc, /updateVariablesWith/, "tavernBridge must expose updateVariablesWith");
  assert.match(bridgeSrc, /executeSlashCommandsWithOptions/, "SillyTavern.getContext must expose executeSlashCommandsWithOptions");
  assert.match(tavernSrc, /TheaterLightShadowWidget/, "TavernCompatRenderer must render static light-frontend widgets via Shadow DOM");
  assert.match(windowSrc, /elaina_theater_preset_html_skin_mode/, "TheaterWindow must persist independent preset HTML skin toggle");

  // 14. Visual cohesion Layers 1+2+3: SmartTheme CSS variable injection, frameless hover controls,
  // 3 per-card stage themes (`parchment`/`nocturne`/`vellum`), and right dockable HUD wing.
  const themeTokensSrc = readFileSync(join(webRoot, "src", "Sandbox", "themeTokens.ts"), "utf8");
  assert.match(themeTokensSrc, /--SmartThemeBodyColor/, "themeTokens must define official SillyTavern --SmartThemeBodyColor");
  assert.match(themeTokensSrc, /--SmartThemeBlurTintColor/, "themeTokens must define --SmartThemeBlurTintColor");
  assert.match(sandboxHostSrc, /applySandboxStageTheme/, "Sandbox host must apply & live-sync stage SmartTheme tokens");
  assert.match(tavernSrc, /group-hover\/widget:opacity-100/, "TavernCompatRenderer must use hover-revealed frameless widget controls");
  assert.match(windowSrc, /elaina_theater_card_stage_themes/, "TheaterWindow must persist per-card stage themes");
  assert.match(windowSrc, /has-status-dock/, "TheaterWindow must support 3-column right dockable HUD wing");
  const folioCssSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterFolio.css"), "utf8");
  assert.match(folioCssSrc, /data-stage-theme="nocturne"/, "TheaterFolio.css must define nocturne dark ink stage theme");
  assert.match(folioCssSrc, /data-stage-theme="vellum"/, "TheaterFolio.css must define vellum clean studio paper theme");

  // 15. UI Polish Wave: consolidated top-bar view popover, dynamic sidecar sparks + expand/send actions,
  // and Codex contextual guide strip + quick-search filters.
  const busSrc = readFileSync(join(webRoot, "src", "Service", "commandBus.ts"), "utf8");
  const apiSrc = readFileSync(join(webRoot, "src", "Service", "theaterApi.ts"), "utf8");
  const codexSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterCodexView.tsx"), "utf8");
  assert.match(busSrc, /theater_generate_sparks/, "commandBus must dispatch theater_generate_sparks");
  assert.match(apiSrc, /generateSparks/, "theaterApi must expose generateSparks");
  assert.match(windowSrc, /viewMenuOpen/, "TheaterWindow must consolidate top-bar view controls into viewMenuOpen popover");
  assert.match(windowSrc, /handleGenerateSparks/, "TheaterWindow must wire dynamic sidecar sparks generation");
  assert.match(windowSrc, /handleExpandSpark/, "TheaterWindow must wire spark expansion via impersonate");
  assert.match(codexSrc, /presetFilterQuery/, "TheaterCodexView must provide sidebar quick search for presets");
  assert.match(codexSrc, /wbFilterQuery/, "TheaterCodexView must provide sidebar quick search for worldbooks");

  // 16. Entity Highlighting Wave: zero-token Memory Tables + MVU statData entity glossing,
  // category-tinted rendering in TheaterStyledRun, and optional external-preset typography guide toggle.
  const entityTerms = rich.extractSessionEntityGlossTerms({
    memoryTables: [
      {
        name: "物品与装备",
        columns: ["物品名称", "说明"],
        rows: [["星尘胸针、银链 x1", "旧教学楼拾得的信物"]],
      },
      {
        name: "地点记录",
        columns: ["地点", "备注"],
        rows: [["翡翠回廊", "三层东侧"]],
      },
    ],
    statData: {
      艾莉: {
        物品: ["伯爵红茶罐"],
        当前地点: ["旧教学楼活动室", "黄昏"],
      },
    },
  });
  const entityNames = entityTerms.map((t) => `${t.category}:${t.term}`);
  assert.ok(entityNames.includes("item:星尘胸针"), "Must extract item from Memory Tables");
  assert.ok(entityNames.includes("item:银链"), "Must strip quantity suffix from Memory Table items");
  assert.ok(entityNames.includes("location:翡翠回廊"), "Must extract location from Memory Tables");
  assert.ok(entityNames.includes("item:伯爵红茶罐"), "Must extract item from MVU statData");
  assert.ok(entityNames.includes("location:旧教学楼活动室"), "Must extract location from MVU statData");

  const tintedRuns = rich.parseTheaterInlineRuns("她递来伯爵红茶罐，又提起翡翠回廊里的星尘胸针。", {
    worldbookTerms: entityTerms,
  });
  const matchedCats = tintedRuns
    .filter((r) => r.worldbookGloss)
    .map((r) => `${r.worldbookGloss.category}:${r.text}`);
  assert.deepEqual(
    matchedCats,
    ["item:伯爵红茶罐", "location:翡翠回廊", "item:星尘胸针"],
    "parseTheaterInlineRuns must annotate prose with category-tagged session entity glosses",
  );
  const styledRunSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterStyledRun.tsx"), "utf8");
  assert.match(styledRunSrc, /shouldTintText/, "TheaterStyledRun must tint narration/action entity gloss ink");
  assert.match(busSrc, /theater_set_typography_guide/, "commandBus must dispatch theater_set_typography_guide");
  assert.match(codexSrc, /injectTypographyGuide/, "TheaterCodexView must expose optional typography guide toggle");

  // 17. Memory Ledger 2.0 Wave: 6-sheet World & Detail Ledger dock view, non-destructive upgrade wiring,
  // and Right Status Wing integration alongside MVU / Card HTML panels.
  const ledgerSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterMemoryLedgerPanel.tsx"), "utf8");
  assert.match(ledgerSrc, /export const TheaterMemoryDockView/, "TheaterMemoryLedgerPanel must export TheaterMemoryDockView");
  assert.match(ledgerSrc, /upgradeTemplate:\s*true/, "TheaterMemoryLedgerPanel must support non-destructive 6-sheet upgrade");
  assert.match(statusDockSrc, /TheaterMemoryDockView/, "TheaterStatusDockWing must mount TheaterMemoryDockView in the Right Status Wing");
  assert.match(busSrc, /upgrade_template/, "commandBus must forward upgrade_template for Memory Ledger");

  // 18. Integrated Card Workshop ("写卡工坊"): lazy studio mount, AI Copilot reviewable proposals,
  // PNG/JSON export, static linter, light-frontend Shadow DOM preview, and workspace sync wiring.
  const workshopSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterCardWorkshop.tsx"), "utf8");
  assert.match(stageOverlaysSrc, /TheaterCardWorkshop/, "TheaterStageOverlays must lazily mount TheaterCardWorkshop");
  assert.match(workshopSrc, /TheaterLightShadowWidget/, "TheaterCardWorkshop must preview light-frontend templates via Shadow DOM");
  assert.match(workshopSrc, /handleAdoptProposal/, "TheaterCardWorkshop must require explicit user adoption for AI proposals");
  assert.match(busSrc, /theater_export_card/, "commandBus must dispatch theater_export_card");
  assert.match(busSrc, /theater_copilot_chat/, "commandBus must dispatch theater_copilot_chat");
  assert.match(busSrc, /theater_export_card_workspace/, "commandBus must dispatch theater_export_card_workspace");

  // 19. Acoustic Foley & Extensible Sound-Pack Wave: Pink/Brown modal engine, sample-pack API,
  // zero plastic sine-wave clicks, and persisted profile/volume controls in view popover & Codex.
  const foleySrc = readFileSync(join(webRoot, "src", "UI", "Theater", "theaterFoley.ts"), "utf8");
  assert.match(foleySrc, /registerPack/, "theaterFoley must expose registerPack for extensible sound packs");
  assert.match(foleySrc, /loadSamplePackFromUrls/, "theaterFoley must support loading external audio sample packs");
  assert.match(foleySrc, /ensurePinkBuffer/, "theaterFoley must use Pink noise instead of harsh raw white noise");
  assert.ok(!/createOscillator/.test(foleySrc), "theaterFoley must not use synthetic oscillator beeps");
  assert.match(windowSrc, /foleyProfile/, "TheaterWindow must sync foleyProfile");
  assert.match(topBarSrc, /foleyProfile/, "TheaterTopBar must expose foleyProfile in view menu");
  assert.match(codexSrc, /loadCustomSample/, "TheaterCodexView must allow custom audio sample overrides");

  // 20. Visual Bugfix Regressions: leading blank gap after HTML comments/thinking, custom
  // <GlobalUpdateVariable_*> & <cot>/<*_cot> stripping, restored prose serif font with widget
  // isolation, and compact <=64px avatar retry glyph in sandbox host.
  const gvuAndLeadingCommentRaw = [
    "<think_nya>",
    "内部推演 893 字",
    "</think_nya><!--</think>-->",
    "<!-- 推演 临时建档：测试 -->",
    "<!-- 推演 部位与动作 -->",
    "<game>",
    "真丝眼罩隔绝了所有光线，窗外雨声渐起。",
    "",
    "她轻轻叹了口气。",
    "</game>",
    "<GlobalStatusPlaceHolderImpl_nsfw_body/>",
    "<GlobalUpdateVariable_nsfw_body>",
    "Update mode to intimate.",
    "<GVUJSONPatch>",
    '[{"op":"replace","path":"/mode","value":"intimate"}]',
    "</GVUJSONPatch>",
    "</GlobalUpdateVariable_nsfw_body>",
    "<story_cot>额外隐藏推演</story_cot>",
    "<cot>常规隐藏推演</cot>",
  ].join("\n");

  const compatClean = tavernPipeline.prepareTavernCompatPageContent({
    rawSource: gvuAndLeadingCommentRaw,
    scripts: [],
    statData: null,
  });
  assert.ok(
    compatClean.prose.startsWith("真丝眼罩隔绝了所有光线"),
    `TavernCompat prose must not start with leading blank lines or comments, got: ${JSON.stringify(compatClean.prose.slice(0, 40))}`,
  );
  assert.ok(
    !compatClean.prose.includes("GlobalUpdateVariable") &&
      !compatClean.prose.includes("GVUJSONPatch") &&
      !compatClean.prose.includes("GlobalStatusPlaceHolderImpl") &&
      !compatClean.prose.includes("<cot>") &&
      !compatClean.prose.includes("story_cot") &&
      !compatClean.prose.includes("<!--"),
    `TavernCompat must strip <GlobalUpdateVariable_*>, <GVUJSONPatch>, <cot>, <*_cot>, and HTML comments, got: ${compatClean.prose}`,
  );
  assert.equal(compatClean.blocks.length, 1, "Clean prose without widgets should emit 1 prose block");
  assert.ok(
    compatClean.blocks[0].kind === "prose" && compatClean.blocks[0].text.startsWith("真丝眼罩隔绝了所有光线"),
    "First TavernCompat prose block must have zero leading blank lines",
  );

  const grimoireClean = rich.extractTheaterStatusBlocks(gvuAndLeadingCommentRaw, "auto", false, []);
  assert.ok(
    grimoireClean.prose.startsWith("真丝眼罩隔绝了所有光线"),
    "Grimoire prose must trim leading comments and blank lines cleanly",
  );
  assert.ok(
    !grimoireClean.prose.includes("GlobalUpdateVariable") &&
      !grimoireClean.prose.includes("GVUJSONPatch") &&
      !grimoireClean.prose.includes("<cot>") &&
      !grimoireClean.prose.includes("story_cot"),
    "Grimoire must strip custom <GlobalUpdateVariable_*> and <cot>/<*_cot> blocks",
  );

  // Unclosed trailing <GlobalUpdateVariable_*> during live streaming must also be stripped
  const streamingGvuTail = "正文还在继续。\n\n<GlobalUpdateVariable_nsfw_body>\n[{\"op\":\"add\"";
  assert.equal(
    rich.stripRawVariableUpdateBlocks(streamingGvuTail).trim(),
    "正文还在继续。",
    "Unclosed trailing <GlobalUpdateVariable_*> must be stripped during streaming",
  );

  // parseTheaterInlineRuns must trim leading blank lines produced by stripped comments or <br>
  const runsAfterComment = rich.parseTheaterInlineRuns("<!-- 推演 A -->\n<!-- 推演 B -->\n\n\n第一段正文");
  assert.ok(
    runsAfterComment.length > 0 && !runsAfterComment[0].isLineBreak && runsAfterComment[0].text.startsWith("第一段正文"),
    `parseTheaterInlineRuns must eliminate leading blank lines after stripped comments, got: ${JSON.stringify(runsAfterComment[0])}`,
  );

  // Prose literary serif font restoration + sandbox & Shadow DOM artistic font parity
  assert.ok(
    !/isZeroChromeCanvas\s*\?\s*["']font-sans["']/.test(windowSrc) &&
      !/isZeroChromeCanvas\s*\?\s*["']font-sans["']/.test(manuscriptStageSrc),
    "TheaterWindow & TheaterManuscriptStage must not replace narrative prose font-serif with font-sans in TavernCompat Canvas mode",
  );
  assert.match(
    folioCssSrc,
    /\.theater-manuscript-para\s*\{[^}]*font-family:\s*var\(--font-serif\)/s,
    "TheaterFolio.css must enforce var(--font-serif) on .theater-manuscript-para",
  );
  const shadowWidgetSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "renderers", "TheaterLightShadowWidget.tsx"),
    "utf8",
  );
  assert.match(
    shadowWidgetSrc,
    /font-family:\s*var\(--font-serif,\s*"LXGW WenKai"/,
    "TheaterLightShadowWidget must inherit artistic serif font stack by default unless card overrides it",
  );
  const sandboxHostHtmlSrc = readFileSync(join(webRoot, "sandbox", "host.html"), "utf8");
  assert.match(
    sandboxHostHtmlSrc,
    /url\("\/fonts\/LXGWWenKai-Regular\.ttf"\)\s*format\("truetype"\)/,
    "Sandbox host.html must register @font-face for LXGW WenKai via /fonts/LXGWWenKai-Regular.ttf",
  );
  assert.match(
    sandboxHostHtmlSrc,
    /url\("\/fonts\/CinzelDecorative-Bold\.ttf"\)\s*format\("truetype"\)/,
    "Sandbox host.html must register @font-face for Cinzel Decorative via /fonts/CinzelDecorative-Bold.ttf",
  );
  assert.match(
    sandboxHostHtmlSrc,
    /font-family:\s*"LXGW WenKai"/,
    "Sandbox host.html default body font-family must start with LXGW WenKai",
  );
  assert.match(
    tavernSrc,
    /group\/widget relative my-2 w-full font-sans/,
    "TavernCompatRenderer must keep inline widget chrome controls crisp sans-serif",
  );

  // Sparks direction chips per-(turnId, direction) cache & auto-generate contract
  assert.match(windowSrc, /sparksCacheByKey/, "TheaterWindow must cache sparks per (turnId, direction)");
  assert.match(windowSrc, /sparksReqSeqRef/, "TheaterWindow must guard sparks generation against mid-flight chip switch races");
  assert.match(windowSrc, /handleSelectSparksChip/, "TheaterWindow must auto-generate uncached non-综合 direction chips on click");

  // TavernHelper global variable & event alias parity (`getAllVariables`, `substituteParams`, `iframe_events`, etc.)
  assert.match(bridgeSrc, /win\.getAllVariables\s*=\s*getAllVariables/, "tavernBridge must expose global window.getAllVariables");
  assert.match(bridgeSrc, /win\.substituteParams\s*=\s*substitudeMacros/, "tavernBridge must expose global window.substituteParams");
  assert.match(bridgeSrc, /win\.insertVariables\s*=\s*insertOrAssignVariables/, "tavernBridge must expose global window.insertVariables");
  assert.match(bridgeSrc, /win\.iframe_events\s*=\s*iframeEvents/, "tavernBridge must expose global window.iframe_events");
  assert.match(bridgeSrc, /win\.stopAudio\s*=\s*stopAudio/, "tavernBridge must expose global window.stopAudio");

  // 21. Session deletion during streaming + TheaterSessionScriptHost ESM import transform & host.ts module promotion
  assert.match(
    windowSrc,
    /if\s*\(\s*sending\s*&&\s*activeSession\?\.id\s*===\s*sessionId\s*\)/,
    "handleDeleteSession must allow deleting inactive sessions while sending and warn when deleting the active streaming session",
  );
  const catalogDrawerSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "overlays", "TheaterCatalogDrawer.tsx"),
    "utf8",
  );
  assert.match(
    catalogDrawerSrc,
    /e\.stopPropagation\(\);\s*void onDeleteSession\(s\.id\)/,
    "TheaterCatalogDrawer 确认删 button must stop propagation cleanly",
  );
  assert.match(
    sandboxHostSrc,
    /hasTopLevelEsmSyntax/,
    "Sandbox host must auto-promote classic scripts with top-level ESM import/export to type='module'",
  );

  // Executable verification of transformSessionScriptForScopedAsync on real ESM MVU scripts
  const scriptHostSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "TheaterSessionScriptHost.tsx"),
    "utf8",
  );
  const helperStart = scriptHostSrc.indexOf("function convertNamedImportSpecifiers");
  const helperEnd = scriptHostSrc.indexOf("function buildSessionScriptHostHtml");
  assert.ok(helperStart > 0 && helperEnd > helperStart, "Must locate transformSessionScriptForScopedAsync helper");
  const helperTranspiled = ts.transpileModule(scriptHostSrc.slice(helperStart, helperEnd), {
    compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
  }).outputText;
  const outHelperPath = join(tempDir, "sessionScriptTransform.mjs");
  writeFileSync(outHelperPath, helperTranspiled, "utf8");
  const { transformSessionScriptForScopedAsync } = await import(
    `${pathToFileURL(outHelperPath).href}?t=${Date.now()}`
  );

  const esmMvuSamples = [
    "import 'https://testingcf.jsdelivr.net/gh/MagicalAstrogy/MagVarUpdate/artifact/bundle.js';",
    [
      "import { registerMvuSchema } from 'https://testingcf.jsdelivr.net/gh/StageDog/tavern_resource/dist/util/mvu_zod.js';",
      "export const Schema = z.object({ a: z.string() });",
      "$(() => { registerMvuSchema(Schema); });",
    ].join("\n"),
    [
      "```javascript",
      "import defVal, { foo as bar } from 'https://example.com/mod.js';",
      "export default function run() { return defVal || bar; }",
      "```",
    ].join("\n"),
    "const { registerMvuSchema } = await import('https://cdn.jsdelivr.net/gh/StageDog/tavern_resource/dist/util/mvu_zod.js');",
    "import { registerMvuSchema } from\n  'https://testingcf.jsdelivr.net/gh/StageDog/tavern_resource/dist/util/mvu_zod.js';\nexport const Schema = z.object({});",
  ];
  for (const sample of esmMvuSamples) {
    const transformed = transformSessionScriptForScopedAsync(sample);
    assert.ok(
      !/(?:^|\n)\s*import\s+['"{*\w]/.test(transformed),
      `Static ESM import must be transformed, got: ${transformed}`,
    );
    assert.ok(
      !/(?:^|\n)\s*export\s+(?:const|default|function)/.test(transformed),
      `Static ESM export must be stripped, got: ${transformed}`,
    );
    assert.ok(
      transformed.includes("__elainaSafeDynamicImport"),
      `Transformed ESM import must route through __elainaSafeDynamicImport, got: ${transformed}`,
    );
    // Must parse cleanly inside an async function body without SyntaxError
    new Function(`return async function(__elainaSafeDynamicImport) {\n${transformed}\n};`);
  }

  // 22. Standalone <正文>...</正文> wrapper stripping + legacy <user>/<char> display macro expansion
  const legacyAngleSample = "<正文>\r\n她搂着<user>胳膊的手臂松开，看向<CHAR>与<user-card>。\r\n</正文>";
  const compatLegacy = tavernPipeline.prepareTavernCompatPageContent({
    rawSource: legacyAngleSample,
    scripts: [],
    statData: null,
    userName: "龙傲天",
    charName: "苏清雪",
  });
  assert.ok(!compatLegacy.prose.includes("<正文>") && !compatLegacy.prose.includes("</正文>"), "TavernCompat must strip <正文> wrapper tags while keeping inner prose");
  assert.ok(
    compatLegacy.prose.includes("她搂着龙傲天胳膊的手臂松开，看向苏清雪与<user-card>"),
    `TavernCompat must expand exact <user>/<char> without corrupting <user-card>, got: ${compatLegacy.prose}`,
  );
  const grimoireLegacy = rich.extractTheaterStatusBlocks(legacyAngleSample, "auto", false, [], {
    userName: "龙傲天",
    charName: "苏清雪",
  });
  assert.ok(!grimoireLegacy.prose.includes("<正文>") && !grimoireLegacy.prose.includes("</正文>"), "Grimoire must strip <正文> wrapper tags while keeping inner prose");
  assert.ok(
    grimoireLegacy.prose.includes("她搂着龙傲天胳膊的手臂松开，看向苏清雪与<user-card>"),
    `Grimoire must expand exact <user>/<char> without corrupting <user-card>, got: ${grimoireLegacy.prose}`,
  );

  // Compact retry UI for small <= 64px avatar boxes in Sandbox host
  assert.match(sandboxHostSrc, /function isCompactImageBox/, "Sandbox host must detect <=64px compact image boxes");
  assert.match(
    sandboxHostSrc,
    /data-elaina-sandbox-img-retry-compact/,
    "Sandbox host must render compact retry glyph button for small avatars",
  );
  assert.match(
    sandboxHostSrc,
    /加载失败，点击重试/,
    "Sandbox host compact retry button must include tooltip title='加载失败，点击重试'",
  );

  // 23. Wave A: Adaptive Card Chameleon & Zero-Parchment Tavern Compat Shell
  const themeTokensPath = join(webRoot, "src", "Sandbox", "themeTokens.ts");
  const cardAccentExtractorPath = join(webRoot, "src", "UI", "Theater", "cardAccentExtractor.ts");
  const canvasStreamViewPath = join(webRoot, "src", "UI", "Theater", "renderers", "TheaterCanvasStreamView.tsx");

  const themeTokensTranspiled = ts.transpileModule(readFileSync(themeTokensPath, "utf8"), {
    compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
  }).outputText;
  const outThemeTokensPath = join(tempDir, "themeTokens.mjs");
  writeFileSync(outThemeTokensPath, themeTokensTranspiled, "utf8");
  const themeMod = await import(`${pathToFileURL(outThemeTokensPath).href}?t=${Date.now()}`);

  const extractorTranspiled = ts
    .transpileModule(readFileSync(cardAccentExtractorPath, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
    })
    .outputText.replace('from "../../Sandbox/themeTokens"', 'from "./themeTokens.mjs"');
  const outExtractorPath = join(tempDir, "cardAccentExtractor.mjs");
  writeFileSync(outExtractorPath, extractorTranspiled, "utf8");
  const accentMod = await import(`${pathToFileURL(outExtractorPath).href}?t=${Date.now()}`);

  // 23a. Pastel pink/rose anime card -> light adaptive palette with chromatic rose accent
  const roseCardHtml = [
    "<style>",
    ".status-card { background: #FFF7FA; border: 1px solid #FF85B3; --accent-color: #EC4899; }",
    ".badge { background: linear-gradient(135deg, #F472B6, #FB7185); color: #831843; }",
    "</style>",
    '<div class="status-card" style="background-color:#FFFFFF">好感度 82%</div>',
  ].join("\n");
  const rosePalette = accentMod.extractAccentFromHtmlSync({
    cardId: "card_rose_test",
    htmlSamples: [roseCardHtml],
  });
  assert.ok(rosePalette, "Chromatic rose HTML card must extract non-null accent palette");
  assert.equal(rosePalette.isDarkCard, false, "Light pastel rose card must resolve isDarkCard=false");
  assert.ok(
    rosePalette.accentHex !== themeMod.NEUTRAL_LIGHT_ACCENT.accentHex,
    `Rose card must extract chromatic accent rather than neutral gray, got ${rosePalette.accentHex}`,
  );
  // LRU cache repeat must return identical palette values
  const rosePaletteCached = accentMod.extractAccentFromHtmlSync({
    cardId: "card_rose_test",
    htmlSamples: [roseCardHtml],
  });
  assert.deepEqual(rosePaletteCached, rosePalette, "LRU accent cache must return deterministic palette");

  // 23b. Dark cyber HUD card -> dark adaptive palette with isDarkCard=true & luminous readable ink
  const cyberCardHtml = [
    "<style>",
    ".hud-root { background: #0B1020; border: 1px solid #00E5FF; --theme-accent: #06B6D4; }",
    ".hud-glow { box-shadow: 0 0 12px #22D3EE; }",
    "</style>",
    '<div class="hud-root" style="background:#0F172A;color:#E2E8F0">SYSTEM ONLINE</div>',
  ].join("\n");
  const cyberPalette = accentMod.extractAccentFromHtmlSync({
    cardId: "card_cyber_test",
    htmlSamples: [cyberCardHtml],
  });
  assert.ok(cyberPalette, "Dark cyber card must extract non-null accent palette");
  assert.equal(cyberPalette.isDarkCard, true, "Dark opaque #0B1020/#0F172A card must resolve isDarkCard=true");

  // 23c. Achromatic / plain card -> null from sync HTML extractor, falling back cleanly to neutral gray
  const neutralSync = accentMod.extractAccentFromHtmlSync({
    cardId: "card_plain_test",
    htmlSamples: ["<style>.box{background:#ffffff;color:#111111;border:1px solid #d1d5db}</style>"],
  });
  assert.equal(neutralSync, null, "Achromatic light card must return null from sync extractor so avatar/neutral fallback runs");
  const neutralResolved = await accentMod.extractCardAccentPalette({
    cardId: "card_plain_test",
    htmlSamples: ["<style>.box{background:#ffffff;color:#111111;border:1px solid #d1d5db}</style>"],
    avatarUrl: null,
  });
  assert.equal(neutralResolved.isDarkCard, false);
  assert.equal(neutralResolved.accentHex, themeMod.NEUTRAL_LIGHT_ACCENT.accentHex);

  // 23d. SmartTheme token resolution for adaptive light porcelain & adaptive dark slate
  const lightSmart = themeMod.resolveSmartThemeTokens("adaptive", rosePalette);
  assert.equal(lightSmart.colorScheme, "light");
  assert.equal(lightSmart.vars["--SmartThemeBodyColor"], "#1F2328", "Adaptive light body color must be crisp neutral charcoal");
  assert.equal(lightSmart.vars["--SmartThemeQuoteColor"], rosePalette.accentInkHex, "Adaptive light quote color must bind to card accentInkHex");
  assert.equal(lightSmart.vars["--card-accent"], rosePalette.accentHex, "Adaptive light tokens must expose --card-accent");

  const darkSmart = themeMod.resolveSmartThemeTokens("adaptive", cyberPalette);
  assert.equal(darkSmart.colorScheme, "dark");
  assert.equal(darkSmart.vars["--SmartThemeBodyColor"], "#E5E7EB", "Adaptive dark body color must be crisp neutral light gray");
  assert.equal(darkSmart.vars["--SmartThemeQuoteColor"], cyberPalette.accentInkHex, "Adaptive dark quote color must bind to luminous card accentInkHex");

  // 23e. Structural zero-parchment & literary-serif invariants across TheaterWindow, CSS, and renderers
  const canvasStreamSrc = readFileSync(canvasStreamViewPath, "utf8");
  assert.match(
    windowSrc,
    /effectiveRenderPipeline === "tavern_compat" \? "adaptive" : "parchment"/,
    "TheaterWindow must default tavern_compat cards to adaptive theme while keeping grimoire on parchment",
  );
  assert.match(
    windowSrc,
    /\{!isModernTavernSurface && \(\s*<div[\s\S]*?border-\[#C5A265\]\/28/,
    "TheaterWindow must hide the brass inner border frame on modern tavern_compat surfaces",
  );
  assert.match(
    windowSrc,
    /\{!isZeroChromeCanvas && !isModernTavernSurface && \(\s*<TheaterBookmarkRail/,
    "TheaterWindow must hide TheaterBookmarkRail on zero-chrome / modern tavern_compat surfaces",
  );
  assert.match(
    quillComposerSrc,
    /modernStage\?:\s*boolean/,
    "TheaterQuillComposer must support modernStage de-stationery mode",
  );
  assert.match(
    quillComposerSrc,
    /theater-modern-send-btn/,
    "TheaterQuillComposer modernStage must render clean circular send button instead of wax seal",
  );
  assert.match(
    folioCssSrc,
    /\.tavern-modern-prose\s*\{[^}]*font-family:\s*var\(--font-serif\)/s,
    "TheaterFolio.css .tavern-modern-prose must preserve var(--font-serif) literary prose font",
  );
  assert.match(
    folioCssSrc,
    /\.theater-stage-root\[data-stage-theme="adaptive"\]/,
    "TheaterFolio.css must define adaptive light porcelain stage rules",
  );
  assert.match(
    folioCssSrc,
    /\.theater-stage-root\[data-stage-theme="adaptive"\]\[data-adaptive-dark="1"\]/,
    "TheaterFolio.css must define adaptive dark slate stage rules",
  );
  assert.match(
    tavernSrc,
    /tavern-modern-prose/,
    "TavernCompatRenderer must apply .tavern-modern-prose on modern surfaces",
  );
  assert.match(
    canvasStreamSrc,
    /tavern-modern-prose/,
    "TheaterCanvasStreamView must apply .tavern-modern-prose on modern surfaces",
  );

  // 24. Typography Polish (#80): tavern_compat 42em reading column (widgets stay full width),
  // real static WenKai font weights (no `100 900` faux bold), `font-synthesis-weight: none`,
  // dialogue weight 500, and calm var(--card-accent) name-highlight underline in tavern_compat.
  assert.match(
    folioCssSrc,
    /\.tavern-prose-column\s*\{[^}]*max-width:\s*42em[^}]*margin-inline:\s*auto/s,
    "TheaterFolio.css must define .tavern-prose-column with max-width: 42em and margin-inline: auto",
  );
  assert.match(
    folioCssSrc,
    /\.theater-manuscript-para\s*\{[^}]*font-synthesis-weight:\s*none/s,
    "TheaterFolio.css must set font-synthesis-weight: none on .theater-manuscript-para",
  );
  assert.match(
    folioCssSrc,
    /\.tavern-modern-prose\s*\{[^}]*font-synthesis-weight:\s*none/s,
    "TheaterFolio.css must set font-synthesis-weight: none on .tavern-modern-prose",
  );
  assert.match(
    shadowWidgetSrc,
    /font-synthesis-weight:\s*none/,
    "TheaterLightShadowWidget must disable synthetic bold via font-synthesis-weight: none",
  );
  assert.match(
    tavernSrc,
    /tavern-prose-column/,
    "TavernCompatRenderer must wrap narrative prose & streaming preview in .tavern-prose-column",
  );
  assert.match(
    tavernSrc,
    /fontWeight:\s*500/,
    "TavernCompatRenderer must set dialogue emphasis weight to 500",
  );
  assert.match(
    tavernSrc,
    /calmGlossMode=\{true\}/,
    "TavernCompatRenderer must enable calmGlossMode for character-name highlights",
  );
  assert.match(
    canvasStreamSrc,
    /tavern-prose-column/,
    "TheaterCanvasStreamView must wrap narrative prose in .tavern-prose-column",
  );
  assert.match(
    canvasStreamSrc,
    /fontWeight:\s*500/,
    "TheaterCanvasStreamView must set dialogue emphasis weight to 500",
  );
  assert.match(
    canvasStreamSrc,
    /calmGlossMode=\{true\}/,
    "TheaterCanvasStreamView must enable calmGlossMode for character-name highlights",
  );
  assert.match(
    styledRunSrc,
    /roleKey === "dialogue" && \(run\.bold \|\| roleStyle\.bold\)[\s\S]*?roleStyle\.fontWeight \?\? 500/,
    "TheaterStyledRun must use fontWeight 500 for dialogue emphasis instead of 600/700",
  );
  assert.match(
    styledRunSrc,
    /fontSynthesisWeight\s*=\s*"none"/,
    "TheaterStyledRun must guard bold emphasis with fontSynthesisWeight = 'none'",
  );
  assert.match(
    styledRunSrc,
    /color-mix\(in srgb,\s*var\(--card-accent,\s*#6B7280\)\s*38%,\s*transparent\)/,
    "TheaterStyledRun calmGlossMode must tint character-name underline with low-opacity var(--card-accent)",
  );

  const appSrc = readFileSync(join(webRoot, "src", "App.tsx"), "utf8");
  assert.ok(
    !/LXGWWenKai[\s\S]{0,220}100 900/.test(appSrc),
    "App.tsx must not declare weight '100 900' for static LXGW WenKai fonts",
  );
  assert.match(
    appSrc,
    /LXGWWenKai-Regular\.woff2["'][\s\S]{0,60}weight:\s*["']400["']/,
    "App.tsx must register LXGWWenKai-Regular.woff2 with weight '400'",
  );
  assert.match(
    appSrc,
    /LXGWWenKai-Medium\.woff2["'],\s*weight:\s*["']500["']/,
    "App.tsx must register LXGWWenKai-Medium.woff2 with weight '500'",
  );
  assert.ok(
    !/font-weight:\s*100\s+900/.test(sandboxHostHtmlSrc),
    "Sandbox host.html must not declare font-weight: 100 900 for static font files",
  );
  assert.match(
    sandboxHostHtmlSrc,
    /url\("\/fonts\/LXGWWenKai-Regular\.woff2"\)\s*format\("woff2"\)[^;]*;\s*font-weight:\s*400;/,
    "Sandbox host.html must declare LXGWWenKai-Regular.woff2 at font-weight: 400",
  );
  assert.match(
    sandboxHostHtmlSrc,
    /url\("\/fonts\/LXGWWenKai-Medium\.woff2"\)\s*format\("woff2"\);\s*font-weight:\s*500;/,
    "Sandbox host.html must declare LXGWWenKai-Medium.woff2 at font-weight: 500",
  );
  assert.match(
    sandboxHostHtmlSrc,
    /font-synthesis-weight:\s*none;/,
    "Sandbox host.html must set font-synthesis-weight: none",
  );

  // 25. Consolidation Wave Part A: CJK text-spacing-trim, collapsed paragraph rhythm (0.7em / 1.8),
  // friendly collapsible sandbox diagnostics, top-bar 「更多」 grouping in tavern_compat, and tabular-nums sans metrics.
  assert.match(
    folioCssSrc,
    /@supports\s*\(text-spacing-trim:\s*trim-start\)[\s\S]*?text-spacing-trim:\s*trim-start;/,
    "TheaterFolio.css must guard text-spacing-trim: trim-start inside @supports for tavern_compat prose",
  );
  assert.match(
    folioCssSrc,
    /\.tavern-prose-flow\s*>\s*\.theater-manuscript-para\s*\{[^}]*margin:\s*0\s+0\s+0\.7em;[^}]*line-height:\s*1\.8;/s,
    "TheaterFolio.css must normalize tavern_compat paragraph rhythm to 0.7em gap and 1.8 line-height",
  );
  assert.match(
    tavernSrc,
    /export function splitTavernProseParagraphs/,
    "TavernCompatRenderer must export splitTavernProseParagraphs to collapse runs of blank lines",
  );
  assert.match(
    tavernSrc,
    /tavern-prose-flow/,
    "TavernCompatRenderer must render split paragraphs inside .tavern-prose-flow",
  );
  assert.match(
    canvasStreamSrc,
    /splitTavernProseParagraphs/,
    "TheaterCanvasStreamView must collapse blank-line runs with splitTavernProseParagraphs",
  );
  assert.match(
    htmlWidgetSrc,
    /张图片加载失败/,
    "TheaterHtmlWidget diagnostics bar must show friendly image-failure summary by default",
  );
  assert.match(
    htmlWidgetSrc,
    /项脚本兼容提示/,
    "TheaterHtmlWidget diagnostics bar must show friendly script compatibility summary by default",
  );
  assert.match(
    htmlWidgetSrc,
    /aria-expanded=\{diagExpanded\}/,
    "TheaterHtmlWidget diagnostics bar must keep raw details behind an expandable toggle",
  );
  assert.match(
    topBarSrc,
    /aria-haspopup="menu"/,
    "TheaterTopBar must provide keyboard-accessible 「更多」 dropdown menu in tavern_compat",
  );
  assert.match(
    topBarSrc,
    /role="menuitem"/,
    "TheaterTopBar 「更多」 dropdown must expose semantic menuitem entries",
  );
  assert.match(
    composerToolbarSrc,
    /fontVariantNumeric:\s*"tabular-nums"/,
    "TheaterComposerToolbar metrics bar must use sans stack with font-variant-numeric: tabular-nums instead of font-mono",
  );

  console.log("Theater Tavern compatibility & dynamic stage checks passed.");
} finally {
  rmSync(tempDir, { recursive: true, force: true });
}
