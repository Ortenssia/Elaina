import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const theaterApiPath = join(webRoot, "src", "Service", "theaterApi.ts");
const theaterTypesPath = join(webRoot, "src", "Service", "theaterTypes.ts");
const theaterDomainHelpersPath = join(webRoot, "src", "Service", "theaterDomainHelpers.ts");
const theaterRichTextPath = join(webRoot, "src", "UI", "Theater", "theaterRichText.ts");
const theaterHtmlWidgetPath = join(webRoot, "src", "UI", "Theater", "TheaterHtmlWidget.tsx");
const theaterWindowPath = join(webRoot, "src", "UI", "Theater", "TheaterWindow.tsx");
const backdropStagePath = join(webRoot, "src", "UI", "Theater", "BackdropStage.tsx");
const grimoireRendererPath = join(webRoot, "src", "UI", "Theater", "renderers", "GrimoirePageRenderer.tsx");
const tavernCompatRendererPath = join(webRoot, "src", "UI", "Theater", "renderers", "TavernCompatRenderer.tsx");
const tavernCompatPipelinePath = join(webRoot, "src", "UI", "Theater", "renderers", "tavernCompatPipeline.ts");
const theaterDisplayRegexPath = join(webRoot, "src", "UI", "Theater", "renderers", "theaterDisplayRegex.ts");
const theaterTurnPipelinePath = join(webRoot, "src", "UI", "Theater", "renderers", "theaterTurnPipeline.ts");

const readOptionalConcat = (paths) =>
  paths.filter((p) => existsSync(p)).map((p) => readFileSync(p, "utf8")).join("\n");

const readTheaterApiBundleSrc = () =>
  readOptionalConcat([theaterTypesPath, theaterDomainHelpersPath, theaterApiPath]);

const readSandboxHostBundleSrc = () =>
  readOptionalConcat([
    join(webRoot, "src", "Sandbox", "host.ts"),
    join(webRoot, "src", "Sandbox", "overlayPinner.ts"),
    join(webRoot, "src", "Sandbox", "legacyParentRewriter.ts"),
  ]);

const tempDir = mkdtempSync(join(tmpdir(), "elaina-theater-stage-check-"));
try {
  const transpileForNode = (srcPath, rewrites = []) => {
    let code = ts.transpileModule(readFileSync(srcPath, "utf8"), {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
      },
    }).outputText;
    for (const [from, to] of rewrites) {
      code = code.replaceAll(from, to);
    }
    return code;
  };

  // Stub commandBus so theaterApi helpers execute purely in Node without Tauri runtime.
  writeFileSync(
    join(tempDir, "commandBus.mjs"),
    "export const commandBus = {};\nexport async function dispatchProtocolPayload() { return null; }\n",
    "utf8",
  );
  writeFileSync(
    join(tempDir, "theaterDisplayRegex.mjs"),
    transpileForNode(theaterDisplayRegexPath),
    "utf8",
  );
  const serviceRewrites = [
    ['from "./commandBus"', 'from "./commandBus.mjs"'],
    ['from "./theaterTypes"', 'from "./theaterTypes.mjs"'],
    ['from "./theaterDomainHelpers"', 'from "./theaterDomainHelpers.mjs"'],
    ['from "../UI/Theater/renderers/theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"'],
  ];
  if (existsSync(theaterTypesPath)) {
    writeFileSync(
      join(tempDir, "theaterTypes.mjs"),
      transpileForNode(theaterTypesPath, serviceRewrites),
      "utf8",
    );
  }
  if (existsSync(theaterDomainHelpersPath)) {
    writeFileSync(
      join(tempDir, "theaterDomainHelpers.mjs"),
      transpileForNode(theaterDomainHelpersPath, serviceRewrites),
      "utf8",
    );
  }
  const transpiled = transpileForNode(theaterApiPath, serviceRewrites);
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

  const theaterStoresDir = join(webRoot, "src", "UI", "Theater", "stores");
  const theaterStoreFiles = existsSync(theaterStoresDir)
    ? readdirSync(theaterStoresDir)
        .filter((name) => /\.(ts|tsx)$/.test(name))
        .sort()
        .map((name) => [
          `stores/${name}`,
          readFileSync(join(theaterStoresDir, name), "utf8"),
        ])
    : [];
  const windowSrc = [
    readFileSync(theaterWindowPath, "utf8"),
    ...theaterStoreFiles.map(([, src]) => src),
  ].join("\n");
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
    ...theaterStoreFiles,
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
  const displayRegexTranspiled = ts.transpileModule(readFileSync(theaterDisplayRegexPath, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText;
  writeFileSync(join(tempDir, "theaterDisplayRegex.mjs"), displayRegexTranspiled, "utf8");

  const richTranspiled = ts
    .transpileModule(readFileSync(theaterRichTextPath, "utf8"), {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
      },
    })
    .outputText.replaceAll('from "./renderers/theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"');
  const outRichPath = join(tempDir, "theaterRichText.mjs");
  writeFileSync(outRichPath, richTranspiled, "utf8");
  const rich = await import(`${pathToFileURL(outRichPath).href}?t=${Date.now()}`);

  const turnPipelineTranspiled = ts
    .transpileModule(readFileSync(theaterTurnPipelinePath, "utf8"), {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
      },
    })
    .outputText.replaceAll('from "../theaterRichText"', 'from "./theaterRichText.mjs"')
    .replaceAll('from "./theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"');
  writeFileSync(join(tempDir, "theaterTurnPipeline.mjs"), turnPipelineTranspiled, "utf8");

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
    .outputText.replaceAll('from "../theaterRichText"', 'from "./theaterRichText.mjs"')
    .replaceAll('from "./theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"')
    .replaceAll('from "./theaterTurnPipeline"', 'from "./theaterTurnPipeline.mjs"');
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

  // Shared-stylesheet propagation (Hemini `<div hidden><style>...</style></div>`) + TRANS-AM & Ny-Gemini sparks
  const heminiSheetScript = {
    id: "rx_hemini_sheet",
    name: "Hemini · 界面样式表",
    enabled: true,
    markdownOnly: true,
    promptOnly: false,
    placement: ["ai_output"],
    findRegex: "/^(?=[\\s\\S]*?<(?:clock|options)\\b)/i",
    replaceString: "<div hidden><style>.hm-clock{color:var(--hm-ink)}.hm-options option{display:block}</style></div>",
  };
  const heminiClockScript = {
    id: "rx_hemini_clock",
    name: "Hemini · 时间栏",
    enabled: true,
    markdownOnly: true,
    promptOnly: false,
    placement: ["ai_output"],
    findRegex: "/<clock>([^<]+)<\\/clock>/gi",
    replaceString: "<div class=\"hm-clock\">$1</div>",
  };
  assert.equal(
    tavernPipeline.scriptProducesHtmlSkinWidget(heminiSheetScript),
    false,
    "Pure shared-stylesheet helper regex must not be stripped as a conflicting full-page card skin",
  );
  const heminiPage = tavernPipeline.prepareTavernCompatPageContent({
    rawSource: "<clock>21:30 | 雨夜</clock>\n\n雨水敲打着窗棂。\n\n<options><option>推开木门</option><option>留在窗边</option></options>",
    scripts: [heminiSheetScript, heminiClockScript],
  });
  assert.equal(
    heminiPage.inlineWidgets.length,
    1,
    "Pure stylesheet regex must NOT emit an empty ghost widget (only the real clock widget mounts)",
  );
  assert.ok(
    Array.isArray(heminiPage.sharedStyles) &&
      heminiPage.sharedStyles.some((s) => s.includes(".hm-clock")),
    "Shared stylesheet CSS must be hoisted into prepared.sharedStyles for Shadow DOM widgets",
  );
  assert.deepEqual(
    rich.extractTheaterNativeSparks(
      "<ta_choices><ta_plot>查明线索</ta_plot><ta_bond>轻声安慰她</ta_bond><ta_fun>开个玩笑</ta_fun><ta_explore>检查书桌</ta_explore></ta_choices>",
    ),
    ["查明线索", "轻声安慰她", "开个玩笑", "检查书桌"],
    "TRANS-AM <ta_choices> must extract cleanly into native sparks",
  );
  assert.deepEqual(
    rich.extractTheaterNativeSparks(
      "<small>下一步：\n1️⃣ 靠近她身旁\n2️⃣ 假装没看见\n3️⃣ 直接开口询问\n4️⃣ 转身离开</small>",
    ),
    ["靠近她身旁", "假装没看见", "直接开口询问", "转身离开"],
    "Ny-Gemini <small> 1️⃣..4️⃣ block must extract cleanly into native sparks",
  );
  assert.deepEqual(
    rich.extractTheaterNativeSparks(
      "<action_options>\n1. 推开图书馆的门\n2. 在走廊继续观察\n</action_options>",
    ),
    ["推开图书馆的门", "在走廊继续观察"],
    "Prime-1.18 <action_options> must extract cleanly into native sparks",
  );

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
    (grimoireCat.presetMetaNotes ?? []).some((n) => n.label === "本幕小结" && n.content.includes("乘车返回公寓")),
    "Grimoire must route standalone <summary> into presetMetaNotes",
  );
  assert.ok(
    (grimoireCat.presetMetaNotes ?? []).some((n) => n.label === "作者附注" && n.content.includes("同居日常")),
    "Grimoire must route <comment> into presetMetaNotes",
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

  const sandboxHostSrc = readSandboxHostBundleSrc();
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
  const apiSrc = readTheaterApiBundleSrc();
  const codexDir = join(webRoot, "src", "UI", "Theater", "Codex");
  const codexSrc = [
    readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterCodexView.tsx"), "utf8"),
    ...(existsSync(codexDir)
      ? readdirSync(codexDir)
          .filter((name) => /\.(ts|tsx)$/.test(name))
          .sort()
          .map((name) => readFileSync(join(codexDir, name), "utf8"))
      : []),
  ].join("\n");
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
    /group\/widget relative pt-6 mb-2 w-full font-sans/,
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
    /if\s*\(\s*sendingRef\.current\s*&&\s*activeSessionIdRef\.current\s*===\s*sessionId\s*\)/,
    "handleDeleteSession must allow deleting inactive sessions while sending and warn when deleting the active streaming session (using refs)",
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
    /\{!isModernTavernSurface && !isWindowMaximized(?:\s*&&\s*!isMobileRuntime)? && \(\s*<div[\s\S]*?border-\[#C5A265\]\/28/,
    "TheaterWindow must hide the brass inner border frame on modern tavern_compat surfaces and maximized windows",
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

  // 24. Typography Polish (#80 + #121): full-width tavern_compat reading flow (no narrow 42em walls),
  // real static WenKai font weights (no `100 900` faux bold), `font-synthesis-weight: none`,
  // dialogue weight 500, and calm var(--card-accent) name-highlight underline in tavern_compat.
  assert.match(
    folioCssSrc,
    /\.tavern-prose-column\s*\{[^}]*max-width:\s*none/s,
    "TheaterFolio.css must keep .tavern-prose-column full-width (max-width: none, no 42em blank walls)",
  );
  assert.ok(
    !/\.tavern-prose-column\s*\{[^}]*max-width:\s*42em/s.test(folioCssSrc),
    "TheaterFolio.css must not constrain .tavern-prose-column to narrow 42em",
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
    /resolveEffectiveTavernTypography/,
    "TavernCompatRenderer must resolve stage typography via resolveEffectiveTavernTypography",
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
    /resolveEffectiveTavernTypography/,
    "TheaterCanvasStreamView must resolve stage typography via resolveEffectiveTavernTypography",
  );
  const typographyHelperSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "theaterTypography.ts"),
    "utf8",
  );
  assert.match(
    typographyHelperSrc,
    /fontWeight:\s*500/,
    "resolveEffectiveTavernTypography must set dialogue emphasis weight to 500",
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

  // 25. Consolidation & Polish (#86 + #121): CJK text-spacing-trim, collapsed paragraph rhythm (0.7em / 1.8),
  // friendly collapsible sandbox diagnostics, flat 1-click top bar + min/max window buttons,
  // unified modern sub-panel theming, and tabular-nums sans metrics.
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
    /export \{ splitTavernProseParagraphs \}/,
    "TavernCompatRenderer must re-export splitTavernProseParagraphs from tavernCompatPipeline",
  );
  assert.match(
    tavernSrc,
    /tavern-prose-flow/,
    "TavernCompatRenderer must render split paragraphs inside .tavern-prose-flow",
  );
  assert.match(
    canvasStreamSrc,
    /splitTavernProseAndHtmlSegments/,
    "TheaterCanvasStreamView must split mixed prose & HTML blocks with splitTavernProseAndHtmlSegments",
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
  assert.ok(
    !/aria-haspopup="menu"/.test(topBarSrc),
    "TheaterTopBar must keep 目录/备忘/图库/藏书阁/工坊/分支树 flat on the top bar without folding into a 更多 menu",
  );
  assert.match(
    topBarSrc,
    /aria-label="最小化妮可冒险谭"/,
    "TheaterTopBar must expose a Minimize window button for frameless Theater window",
  );
  assert.match(
    windowSrc,
    /toggleMaximize/,
    "TheaterWindow must wire Maximize/Restore window control via getCurrentWindow().toggleMaximize()",
  );
  assert.match(
    topBarSrc,
    /onToggleMaximizeWindow/,
    "TheaterTopBar must invoke lifted onToggleMaximizeWindow prop for Maximize/Restore controls",
  );
  assert.match(
    topBarSrc,
    /onDoubleClick=/,
    "TheaterTopBar header must support double-click to toggle maximize",
  );
  assert.match(
    windowSrc,
    /data-modern-chrome=\{isModernTavernSurface \? "1" : "0"\}/,
    "TheaterWindow must expose data-modern-chrome hook on .theater-stage-root",
  );
  assert.match(
    folioCssSrc,
    /\.theater-stage-root\[data-modern-chrome="1"\]\s+\.theater-subpanel/,
    "TheaterFolio.css must unify all Theater sub-panels/drawers/popovers under data-modern-chrome='1'",
  );
  assert.match(
    folioCssSrc,
    /\.theater-stage-root\[data-modern-chrome="1"\]\[data-adaptive-dark="1"\]\s+\.theater-subpanel/,
    "TheaterFolio.css must adapt all Theater sub-panels/drawers/popovers to dark slate when data-adaptive-dark='1'",
  );
  assert.match(
    composerToolbarSrc,
    /fontVariantNumeric:\s*"tabular-nums"/,
    "TheaterComposerToolbar metrics bar must use sans stack with font-variant-numeric: tabular-nums instead of font-mono",
  );

  // 26. Meowssiah Cat Oracle sandbox virtual parentWindow alias shim & SillyTavern.saveSettingsDebounced (#130)
  assert.match(
    sandboxHostSrc,
    /win\.__elainaVirtualParentWindow\s*=/,
    "Sandbox host must install __elainaVirtualParentWindow for aliased parentWindow = window.parent scripts",
  );
  assert.match(
    sandboxHostSrc,
    /querySelectorAll\(sel:\s*string\)/,
    "Sandbox virtual parentDocument must implement querySelectorAll (handling iframe/send_textarea/send_but)",
  );
  assert.match(
    bridgeSrc,
    /saveSettingsDebounced/,
    "tavernBridge must expose saveSettingsDebounced on SillyTavern and SillyTavern.getContext()",
  );
  assert.match(
    windowSrc,
    /mode:\s*"replace"/,
    "handleWidgetSetInputStable must replace composer draft so incremental /setinput updates work repeatedly",
  );

  // 27. Per-segment prose/HTML splitting (#135): trailing `<details>` status panel must NOT pull
  // preceding plain Chinese prose into Shadow DOM (preserving dialogue coloring & gloss underlines).
  const turn7MixedSample = [
    "“少爷，今晚风大，还数呼吸？”",
    "",
    "卧室里彻底安静下来，只剩下窗外偶尔掠过的夜风声，她裸露的手掌还稳稳地贴在你的腰侧皮肤上。",
    "",
    "<details>",
    "<summary>状态栏</summary>",
    '<div style="background:rgba(255,240,245,.92);padding:10px">',
    '  <div style="display:flex">',
    '    <span>⏳ 时间：<span style="color:#614652">深夜</span></span>',
    "  </div>",
    "",
    '  <div style="margin-top:6px">好感度：92</div>',
    "</div>",
    "</details>",
  ].join("\n");
  const mixedSegs = tavernPipeline.splitTavernProseAndHtmlSegments(turn7MixedSample);
  assert.equal(mixedSegs.length, 3, `Expected 2 prose paragraphs + 1 intact <details> html block, got ${mixedSegs.length}`);
  assert.equal(mixedSegs[0].kind, "prose");
  assert.ok(mixedSegs[0].text.includes("少爷，今晚风大"));
  assert.equal(mixedSegs[1].kind, "prose");
  assert.ok(mixedSegs[1].text.includes("卧室里彻底安静下来"));
  assert.equal(mixedSegs[2].kind, "html");
  assert.equal(mixedSegs[2].isBlockHtml, true);
  assert.ok(
    mixedSegs[2].text.startsWith("<details>") &&
      mixedSegs[2].text.endsWith("</details>") &&
      mixedSegs[2].text.includes("好感度：92"),
    "Balanced multi-line <details> with nested <div> and blank lines must remain ONE intact html segment",
  );

  // Also test inline-styled paragraph stays html (isBlockHtml=false) while adjacent plain paragraph stays prose
  const inlineAndPlain = '第一段普通对话「你好」。\n\n<span style="color:#ec4899">粉色提示</span>\n\n第三段旁白。';
  const inlineSegs = tavernPipeline.splitTavernProseAndHtmlSegments(inlineAndPlain);
  assert.deepEqual(
    inlineSegs.map((s) => `${s.kind}:${Boolean(s.isBlockHtml)}`),
    ["prose:false", "html:false", "prose:false"],
    "Inline-styled paragraph must stay html(isBlockHtml=false) without swallowing neighboring plain prose",
  );

  // Verify against real Turn 7 session fixture on disk when present
  const turn7FixturePath = join(webRoot, "..", "..", "Data", "Theater", "sessions", "theater_1798060775103_92.json");
  try {
    const sessJson = JSON.parse(readFileSync(turn7FixturePath, "utf8"));
    const stageTurns = (sessJson.turns || []).filter((t) => t.role === "stage");
    const realTurn7 = stageTurns[6];
    if (realTurn7?.rawOutput) {
      const prep7 = tavernPipeline.prepareTavernCompatPageContent({
        rawSource: realTurn7.rawOutput,
        scripts: [],
        statData: null,
      });
      const segs7 = prep7.blocks.flatMap((b) =>
        b.kind === "prose" ? tavernPipeline.splitTavernProseAndHtmlSegments(b.text) : [],
      );
      const proseSegs7 = segs7.filter((s) => s.kind === "prose");
      const detailsSeg7 = segs7.find((s) => s.kind === "html" && s.text.includes("<details>"));
      assert.ok(
        proseSegs7.length >= 5,
        `Real Turn 7 must preserve >=5 plain prose paragraphs outside Shadow DOM, got ${proseSegs7.length}`,
      );
      assert.ok(
        detailsSeg7 && detailsSeg7.isBlockHtml === true && detailsSeg7.text.includes("</details>"),
        "Real Turn 7 must extract the trailing <details> status bar as a single block HTML segment",
      );
    }
  } catch {
    // Optional local session fixture absent in clean checkouts
  }

  // 28. Bare local-gallery Markdown image parsing (`![alt](cg_smile.png)`) & lightbox wiring (#141)
  const localImgRuns = rich.parseTheaterInlineRuns(
    "她回过头来。\n\n![微笑立绘](cg_smile.png)\n\n![雨夜场景](scenes/night rain.webp)",
  );
  const parsedImgs = localImgRuns.filter((r) => r.inlineImage).map((r) => r.inlineImage);
  assert.deepEqual(
    parsedImgs,
    [
      { url: "cg_smile.png", alt: "微笑立绘" },
      { url: "scenes/night rain.webp", alt: "雨夜场景" },
    ],
    `parseTheaterInlineRuns must parse bare local gallery filenames & subpaths into inlineImage runs, got: ${JSON.stringify(parsedImgs)}`,
  );
  assert.match(
    styledRunSrc,
    /resolveLocalGalleryOverride\((?:url|cleanRawUrl)\)/,
    "TheaterInlineImagePlate must resolve bare filenames via resolveLocalGalleryOverride",
  );
  assert.match(
    styledRunSrc,
    /resolveTheaterImageUrl\(/,
    "TheaterInlineImagePlate must delegate gallery/proxy resolution via theaterMediaProxy.resolveTheaterImageUrl",
  );
  assert.match(
    styledRunSrc,
    /subscribeLocalGalleryChanges/,
    "TheaterInlineImagePlate must subscribe to local gallery updates",
  );
  assert.match(
    styledRunSrc,
    /dispatchOpenTheaterLightbox/,
    "TheaterInlineImagePlate must support click-to-lightbox zoom",
  );

  // 29. SPreset `<details><summary>` shielding against Meowssiah `!s.includes('</summary>')` (#140/#141)
  const presetRuntimePath = join(webRoot, "src", "Sandbox", "presetRuntime.ts");
  const presetRuntimeSrc = readFileSync(presetRuntimePath, "utf8");
  const presetRuntimeTranspiled = ts
    .transpileModule(presetRuntimeSrc, {
      compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
    })
    .outputText.replace(
      'from "./ejsRuntime"',
      'from "data:text/javascript,export function createEjsTemplateRuntime(){return {};}"',
    );
  const outPresetRuntimePath = join(tempDir, "presetRuntime.mjs");
  writeFileSync(outPresetRuntimePath, presetRuntimeTranspiled, "utf8");
  const presetRuntimeMod = await import(`${pathToFileURL(outPresetRuntimePath).href}?t=${Date.now()}`);
  const sampleReq = {
    messages: [
      {
        role: "system",
        content:
          "<details><summary>[[ARIKA_GALLERY_ICON]] 状态栏</summary><div>好感度 80</div></details>",
      },
      {
        role: "system",
        content: "<summary>旧版纯记忆摘要块</summary>",
      },
      {
        role: "assistant",
        content: "<details><summary>历史正文折页</summary><div>保留原样</div></details>",
      },
    ],
  };
  const shielded = presetRuntimeMod.shieldRequestSystemDetailsSummaries(sampleReq);
  assert.equal(shielded, true, "System worldbook <details><summary> must be shielded before SPreset script");
  assert.ok(
    !sampleReq.messages[0].content.includes("</summary>"),
    "Shielded system <details> block must hide </summary> from !s.includes('</summary>') filter",
  );
  assert.ok(
    sampleReq.messages[1].content.includes("</summary>"),
    "Standalone non-<details> <summary> block must remain filterable",
  );
  assert.ok(
    sampleReq.messages[2].content.includes("</summary>"),
    "Assistant history turns must NOT be shielded",
  );
  // Simulate Meowssiah `isValidWiChunk`: keep only system chunks without `</summary>`
  sampleReq.messages = sampleReq.messages.filter(
    (m) => m.role !== "system" || !String(m.content).includes("</summary>"),
  );
  presetRuntimeMod.restoreDetailsSummaryDeep(sampleReq.messages);
  assert.equal(sampleReq.messages.length, 2, "Card <details><summary> must survive while standalone <summary> is filtered");
  assert.equal(
    sampleReq.messages[0].content,
    "<details><summary>[[ARIKA_GALLERY_ICON]] 状态栏</summary><div>好感度 80</div></details>",
    "Restored system worldbook message must contain exact original </summary> tag intact",
  );

  // 30. TavernCompat card_html dossier default, dark/light TheaterStatusCard rules & quick A-/A+ font controls (#151)
  const typographySrc = readFileSync(join(webRoot, "src", "UI", "Theater", "theaterTypography.ts"), "utf8");
  assert.match(
    typographySrc,
    /baseFontSize:\s*16\.5/,
    "theaterTypography.ts must raise default baseFontSize to 16.5",
  );
  assert.match(
    windowSrc,
    /delta === "reset"\s*\?\s*16\.5/,
    "TheaterWindow handleAdjustFontSize reset must restore default 16.5px",
  );
  assert.match(
    windowSrc,
    /effectiveRenderPipeline === "tavern_compat" && cardHtmlWidgets\.statusWidgets\.length > 0\s*\?\s*"card_html"\s*:\s*"grimoire"/,
    "TheaterWindow must default leftDossierView to card_html in tavern_compat when statusWidgets exist",
  );
  assert.match(
    topBarSrc,
    /aria-label="减小正文字号"[\s\S]*?aria-label="重置正文字号"[\s\S]*?aria-label="增大正文字号"/,
    "TheaterTopBar view popover must expose quick A- / reset / A+ font size controls",
  );
  assert.match(
    folioCssSrc,
    /\.theater-stage-root\[data-modern-chrome="1"\]\[data-adaptive-dark="1"\]\s+\.theater-status-card/,
    "TheaterFolio.css must theme .theater-status-card for dark modern stages",
  );
  assert.match(
    folioCssSrc,
    /\.theater-stage-root\[data-modern-chrome="1"\]:not\(\[data-adaptive-dark="1"\]\)\s+\.theater-status-card/,
    "TheaterFolio.css must theme .theater-status-card cleanly for light modern stages",
  );

  // 31. Theater open-speed & memory perf wave (#160): slim catalog + on-demand theater_card hydration,
  // parallel initial load, warm module cache, deduplicated widget extraction, lazy gallery/modal memos,
  // cached/deferred session script host, normalized empty localGallery heavySig, and 6-floor stream history window.
  const commandBusSrc = readFileSync(join(webRoot, "src", "Service", "commandBus.ts"), "utf8");
  const theaterApiSrc = readTheaterApiBundleSrc();
  const cardCompatSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "cardCompatibility.ts"), "utf8");
  const galleryHookSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterGalleryCache.ts"), "utf8");

  assert.match(
    commandBusSrc,
    /scope:\s*"theater_state"[\s\S]{0,220}slim:\s*true[\s\S]{0,120}activeCardId/,
    "commandBus.getTheaterState must forward slim & activeCardId options",
  );
  assert.match(
    commandBusSrc,
    /scope:\s*"theater_card"/,
    "commandBus must expose getTheaterCard calling scope='theater_card'",
  );
  assert.match(
    theaterApiSrc,
    /isSummary\?:\s*boolean/,
    "TheaterCharacterCard type must declare optional summary fields (isSummary, counts)",
  );
  assert.match(
    theaterApiSrc,
    /getCard:\s*async\s*\(cardId:\s*string\)/,
    "theaterApi must expose getCard(cardId) for on-demand full card hydration",
  );
  assert.match(
    cardCompatSrc,
    /if\s*\(card\.isSummary\)/,
    "analyzeCardCompatibility must take O(1) fast-path when card.isSummary is true",
  );
  assert.match(
    windowSrc,
    /const theaterWarmCache:\s*TheaterWarmModuleCache/,
    "TheaterWindow must retain warm module-level catalog/session cache for instant reopen",
  );
  assert.match(
    windowSrc,
    /Promise\.all\(\[\s*theaterApi\.getState\(\{\s*slim:\s*true,\s*activeCardId:\s*speculativeCardId\s*\}\)/s,
    "TheaterWindow loadState must fire slim theater_state and speculative getSession in parallel",
  );
  assert.match(
    windowSrc,
    /const ensureFullCard = useCallback/,
    "TheaterWindow must provide deduplicated ensureFullCard on-demand hydrator",
  );
  assert.ok(
    !/extractCardHtmlWidgets\(/.test(windowSrc),
    "TheaterWindow must derive cardHtmlWidgets from preparedActiveTavernPage instead of calling extractCardHtmlWidgets a second time",
  );
  assert.match(
    windowSrc,
    /if\s*\(!drawerOpen\)\s*\{\s*return\s*\{\s*entries:\s*\[\],\s*orphanedSessions:\s*\[\]\s*\};/,
    "TheaterWindow must defer bookcaseData aggregation while Catalog drawer is closed",
  );
  assert.match(
    windowSrc,
    /if\s*\(!chapterJumpOpen && bookmarkRailHidden\)\s*\{\s*const activePage = stagePages\[activePageIndex\];[\s\S]{0,160}onDemand\[activePageIndex\] = buildEntry\(activePage, activePageIndex\);/,
    "TheaterWindow must defer full chapterIndexEntries scan while building only the active page entry on demand when chapter jump & bookmark rail are hidden",
  );
  assert.match(
    windowSrc,
    /if\s*\(currentPageOrdinal > 1 && !openingPickerState\)\s*return\s*\[\];/,
    "TheaterWindow must defer classifyCardOpenings when past page 1 and opening picker is closed",
  );
  assert.match(
    galleryHookSrc,
    /const galleryActive = galleryOpen \|\| Boolean\(lightboxState\);[\s\S]{0,400}if\s*\(!galleryActive\)\s*return\s*\[\];/,
    "useTheaterGalleryCache must defer synchronous collectCardGalleryItems while gallery & lightbox are closed",
  );
  assert.match(
    galleryHookSrc,
    /galleryCountCacheByKey/,
    "useTheaterGalleryCache must cache gallery badge counts asynchronously",
  );
  assert.match(
    scriptHostSrc,
    /const scriptTransformCache = new Map/,
    "TheaterSessionScriptHost must LRU-cache transformSessionScriptForScopedAsync results",
  );
  assert.match(
    scriptHostSrc,
    /const \[deferredMountReady, setDeferredMountReady\] = useState\(false\)/,
    "TheaterSessionScriptHost must defer hidden script-host iframe mount until after first paint",
  );
  assert.match(
    htmlWidgetSrc,
    /computeHeavySeedSignature[\s\S]*?galleryEntries\.length > 0 \? \(seed\.localGallery\?\.cardId \?\? ""\) : ""/,
    "TheaterHtmlWidget computeHeavySeedSignature must normalize empty localGallery to avoid redundant post-mount state patch",
  );
  assert.match(
    canvasStreamSrc,
    /const INITIAL_STREAM_HISTORY_LIMIT = 6;/,
    "TheaterCanvasStreamHistory must cap initial mounted historical floors at 6",
  );
  assert.match(
    canvasStreamSrc,
    /加载更早/,
    "TheaterCanvasStreamHistory must render an interactive button to expand older hidden floors",
  );
  assert.match(
    catalogDrawerSrc,
    /card\.lorebookCount \?\? card\.lorebook\.length/,
    "TheaterCatalogDrawer must display slim lorebookCount before full card hydration",
  );

  // 32. Theater Narrative Reader Engine & Bespoke 1.5px SVG UI (#166)
  const readingSegmentsPath = join(webRoot, "src", "UI", "Theater", "theaterReadingSegments.ts");
  const readerHookPath = join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterReader.ts");
  const readerBarPath = join(webRoot, "src", "UI", "Theater", "TheaterReaderBar.tsx");
  const chapterBarPath = join(webRoot, "src", "UI", "Theater", "TheaterChapterBar.tsx");

  const readingSegmentsTranspiled = ts
    .transpileModule(readFileSync(readingSegmentsPath, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
    })
    .outputText.replaceAll(
      'from "./renderers/tavernCompatPipeline"',
      'from "./tavernCompatPipeline.mjs"',
    )
    .replaceAll('from "./renderers/theaterTurnPipeline"', 'from "./theaterTurnPipeline.mjs"')
    .replaceAll('from "./theaterRichText"', 'from "./theaterRichText.mjs"');
  const outReadingSegsPath = join(tempDir, "theaterReadingSegments.mjs");
  writeFileSync(outReadingSegsPath, readingSegmentsTranspiled, "utf8");
  const readingSegsMod = await import(`${pathToFileURL(outReadingSegsPath).href}?t=${Date.now()}`);

  // 32a. Clean prose extraction, skipping <think>/<details>/Markdown/images/dividers, narration vs dialogue split
  const sampleParagraphs = [
    "<think>内部推理不应被朗读</think>**夜风**拂过窗台，她轻声问道：「今晚的月色真美，你要不要和我一起去露台看看？」",
    "![微笑立绘](cg_smile.png)\n---\n✦\n[回廊](https://example.com)尽头传来轻柔脚步声，他说：“走吧，别让茶凉了。”<details><summary>状态</summary><div>隐藏</div></details>",
    "这一段是纯粹的旁白描写，没有任何引号对白，用来测试超长句子的自动切分能力，沿着古老的石板路一路向南走去，灯火在雨幕中拉出细长的倒影，远处钟楼的指针缓缓滑过午夜十二点，空气里弥漫着湿润的苔藓与松木香气，令人不由得放慢了脚步去倾听整座城市的呼吸。",
  ];
  const allSegs = readingSegsMod.extractTheaterReadingSegments({
    paragraphs: sampleParagraphs,
    scope: "all",
  });
  assert.ok(allSegs.length >= 5, `Expected >=5 speech segments across 3 paragraphs, got ${allSegs.length}`);
  for (const seg of allSegs) {
    assert.ok(!seg.text.includes("内部推理"), "Must strip <think> blocks from speech segments");
    assert.ok(!seg.text.includes("cg_smile.png"), "Must strip Markdown image embeds from speech segments");
    assert.ok(!seg.text.includes("隐藏"), "Must strip <details> blocks from speech segments");
    assert.ok(!seg.text.includes("**"), "Must strip Markdown bold markers");
    assert.ok(!seg.text.includes("https://"), "Must unwrap Markdown links to plain label");
    assert.ok(
      seg.text.length <= 86,
      `Each speech segment must stay bounded (<= 86 chars), got ${seg.text.length}: ${seg.text}`,
    );
  }
  assert.ok(
    allSegs.some((s) => s.kind === "narration" && s.paragraphIndex === 0 && s.text.includes("夜风拂过窗台")),
    "Paragraph 0 narration must stay aligned at paragraphIndex=0",
  );
  assert.ok(
    allSegs.some((s) => s.kind === "dialogue" && s.paragraphIndex === 0 && s.text.includes("今晚的月色真美")),
    "Paragraph 0 quoted 「...」 text must be classified as dialogue",
  );
  assert.ok(
    allSegs.some((s) => s.kind === "dialogue" && s.paragraphIndex === 1 && s.text.includes("走吧，别让茶凉了")),
    "Paragraph 1 quoted “...” text must be classified as dialogue",
  );

  // 32b. Dialogue-only scope filtering
  const dialogueOnlySegs = readingSegsMod.extractTheaterReadingSegments({
    paragraphs: sampleParagraphs,
    scope: "dialogue",
  });
  assert.equal(dialogueOnlySegs.length, 2, `Expected exactly 2 dialogue segments, got ${dialogueOnlySegs.length}`);
  assert.ok(
    dialogueOnlySegs.every((s) => s.kind === "dialogue"),
    "scope='dialogue' must keep only dialogue segments",
  );
  const emptyDialogueSegs = readingSegsMod.extractTheaterReadingSegments({
    paragraphs: ["纯旁白段落，没有对话。"],
    scope: "dialogue",
  });
  assert.equal(emptyDialogueSegs.length, 0, "scope='dialogue' on narration-only page must return []");

  // 32c. Exact 1-to-1 paragraph alignment with prepareTavernCompatPageContent
  const readerPrepared = tavernPipeline.prepareTavernCompatPageContent({
    rawSource: "第一段旁白。「你好。」\n\n第二段正文。\n\n<details><summary>状态</summary><div>OK</div></details>",
    scripts: [],
    statData: null,
  });
  const plainParas = readingSegsMod.extractPlainProseParagraphsFromPreparedPage(readerPrepared);
  assert.equal(plainParas.length, 2, `Expected 2 plain prose paragraphs excluding <details>, got ${plainParas.length}`);

  // 32d. Bespoke 1.5px SVG aesthetic constraint (ZERO crude Unicode playback glyphs) & Lookahead-2 engine checks
  const readerBarSrc = readFileSync(readerBarPath, "utf8");
  const chapterBarSrc = readFileSync(chapterBarPath, "utf8");
  const readerHookSrc = readFileSync(readerHookPath, "utf8");

  const forbiddenPlaybackGlyphRe = /[▶⏸⏹🔊⏭⏮]/u;
  assert.ok(
    !forbiddenPlaybackGlyphRe.test(readerBarSrc),
    "TheaterReaderBar.tsx must NEVER use crude Unicode playback symbols (▶ ⏸ ⏹ 🔊 ⏭ ⏮)",
  );
  assert.ok(
    !forbiddenPlaybackGlyphRe.test(chapterBarSrc),
    "TheaterChapterBar.tsx must NEVER use crude Unicode playback symbols (▶ ⏸ ⏹ 🔊 ⏭ ⏮)",
  );
  assert.match(
    readerBarSrc,
    /strokeWidth="1\.5"[\s\S]*?strokeLinecap="round"/,
    "TheaterReaderBar must render bespoke 1.5px stroke linear SVGs",
  );
  assert.match(
    chapterBarSrc,
    /<ReaderWaveformIcon/,
    "TheaterChapterBar must render bespoke linear ReaderWaveformIcon on 朗读 button",
  );
  const turnBlocksSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "renderers", "theaterTurnBlocks.tsx"),
    "utf8",
  );
  assert.match(
    tavernSrc,
    /<TheaterReaderParagraphShell/,
    "TavernCompatRenderer must delegate paragraph shell (data-reader-para + ReaderWaveformIcon) to TheaterReaderParagraphShell",
  );
  assert.match(
    grimoireSrc,
    /<TheaterReaderParagraphShell/,
    "GrimoirePageRenderer must delegate paragraph shell (data-reader-para + ReaderWaveformIcon) to TheaterReaderParagraphShell",
  );
  assert.match(
    turnBlocksSrc,
    /data-reader-para=\{paragraphIndex\}[\s\S]*?<ReaderWaveformIcon/,
    "TheaterReaderParagraphShell in theaterTurnBlocks.tsx must decorate paragraphs with data-reader-para and linear ReaderWaveformIcon hover trigger",
  );
  assert.match(
    readerHookSrc,
    /cpuWarmed < 2[\s\S]{0,260}void prefetchSegment\(cand\)/,
    "useTheaterReader must implement lookahead-2 Kokoro CPU prefetching",
  );
  assert.match(
    readerHookSrc,
    /provider:\s*"kokoro-zh-native"/,
    "useTheaterReader must route default Chinese reading to kokoro-zh-native",
  );
  assert.match(
    commandBusSrc,
    /scope:\s*"theater_tts_voices"/,
    "commandBus must expose getTheaterTtsVoices calling scope='theater_tts_voices'",
  );
  assert.match(
    commandBusSrc,
    /prepareCachedSpeech[\s\S]{0,900}speed:\s*options\.speed/,
    "commandBus.prepareCachedSpeech must forward optional speed parameter to service.tts",
  );

  // 33. Maximized 4-corner flush fix, centralized sub-panel mutual exclusion, ReaderBar polish & Companion layout lock (#174)
  const companionStageSrc = readFileSync(join(webRoot, "src", "UI", "CompanionStage.tsx"), "utf8");
  assert.match(
    windowSrc,
    /data-window-maximized=\{isWindowMaximized(?:\s*\|\|\s*isMobileRuntime)? \? "1" : "0"\}/,
    "TheaterWindow must expose data-window-maximized hook on .theater-stage-root",
  );
  assert.match(
    windowSrc,
    /isWindowMaximized(?:\s*\|\|\s*isMobileRuntime)? \? "rounded-none border-0"/,
    "TheaterWindow must drop rounded corners and border when maximized to eliminate 4-corner cutouts",
  );
  assert.match(
    windowSrc,
    /const closeAllSubPanels = useCallback/,
    "TheaterWindow must centralize sub-panel dismissal via closeAllSubPanels",
  );
  assert.match(
    windowSrc,
    /const toggleSubPanel = useCallback/,
    "TheaterWindow must centralize sub-panel mutual exclusion via toggleSubPanel",
  );
  assert.match(
    readerBarSrc,
    /export function formatKokoroVoiceLabel/,
    "TheaterReaderBar must format raw Kokoro voice IDs into localized Chinese/English labels",
  );
  assert.match(
    readerBarSrc,
    /label:\s*"中文女声"[\s\S]*?label:\s*"中文男声"[\s\S]*?label:\s*"英文声线"/,
    "TheaterReaderBar voice Radix Select must group speakers under 中文女声, 中文男声, and 英文声线",
  );
  assert.ok(
    !/\.replace\(\/0\$\/,\s*""\)/.test(readerBarSrc),
    "TheaterReaderBar speed formatter must NOT strip trailing zero from 1.0 (preventing '1.×' truncation)",
  );
  assert.match(
    companionStageSrc,
    /const LAYOUT_SCHEMA_VERSION = "2";[\s\S]{0,600}elaina_layout_schema_version/,
    "CompanionStage must run one-time layout schema v2 migration to clear stale pre-Part-B offsets",
  );
  assert.match(
    companionStageSrc,
    /const layoutLocked = theaterOpen \|\| showSettings \|\| !isWindowReady \|\| desktopGeometryChanging\(\);/,
    "CompanionStage must lock viewport resize, persistence, and 220ms recovery during startup/modals",
  );
  assert.match(
    appSrc,
    /isWindowReady:\s*windowShell\.isWindowReady/,
    "App.tsx must pass windowShell.isWindowReady into CompanionStageModel",
  );

  // 34. Phase B: IndexTTS-2.5 Dual-Track Voice Cloning & 8-Dim Emotion Controls (#197)
  assert.match(
    commandBusSrc,
    /emo_vector:\s*options\.emoVector[\s\S]{0,180}emo_alpha:\s*options\.emoAlpha[\s\S]{0,180}emo_audio_path:\s*options\.emoAudioPath/,
    "commandBus.prepareCachedSpeech must forward emo_vector, emo_alpha, and emo_audio_path to service.tts",
  );
  assert.match(
    theaterApiSrc,
    /export interface TheaterIndexTts25Metadata[\s\S]{0,500}DEFAULT_INDEXTTS25_EMOTION_LABELS[\s\S]{0,500}DEFAULT_INDEXTTS25_EMOTION_PRESETS/,
    "theaterApi.ts must define TheaterIndexTts25Metadata and 8-dim emotion labels/presets",
  );
  assert.match(
    readerHookSrc,
    /export type TheaterReaderEngineMode = "dual" \| "kokoro" \| "indextts25";/,
    "useTheaterReader must expose 3-way engineMode ('dual' | 'kokoro' | 'indextts25')",
  );
  assert.match(
    readerHookSrc,
    /provider:\s*"indextts25-native"[\s\S]{0,240}emoVector:\s*p\.indexEmoVector[\s\S]{0,120}emoAlpha:\s*p\.indexEmoAlpha/,
    "useTheaterReader must dispatch indextts25-native with refAudioPath, emoVector, and emoAlpha",
  );
  assert.match(
    readerHookSrc,
    /if \(curIsIndex\)\s*\{\s*pumpGpuPrefetchQueue\(index, genId, segList\);\s*\}/,
    "useTheaterReader must kick off serial GPU prefetch queue after current IndexTTS-2.5 synthesis",
  );
  assert.match(
    readerBarSrc,
    /双轨（旁白快\/对白情）[\s\S]*?纯 Kokoro[\s\S]*?纯 IndexTTS-2\.5[\s\S]*?aria-label="朗读引擎模式"/,
    "TheaterReaderBar must render the 3-way engine mode selector inside the voice popover",
  );
  assert.match(
    readerBarSrc,
    /data-testid="reader-emo-sliders"[\s\S]*?情感强度[\s\S]*?情感维度/,
    "TheaterReaderBar must render collapsible 8-dim emotion sliders and intensity slider",
  );

  // 35. Native Consciousness / Dynamic Persona Analyzer (RUBY Card & Template Compatible, standalone `意识` drawer) (#206 + Bundle C)
  const personaPanelSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "TheaterPersonaAnalyzerPanel.tsx"),
    "utf8",
  );
  const consciousnessDrawerSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "overlays", "TheaterConsciousnessDrawer.tsx"),
    "utf8",
  );
  const notesDrawerSrc = readFileSync(
    join(webRoot, "src", "UI", "Theater", "overlays", "TheaterNotesDrawer.tsx"),
    "utf8",
  );
  assert.match(
    commandBusSrc,
    /action:\s*"theater_update_persona_analyzer"[\s\S]{0,1400}action:\s*"theater_run_persona_analyzer"[\s\S]{0,1200}action:\s*"theater_update_persona_dossier_entry"/,
    "commandBus must wire all 3 Dynamic Persona Analyzer commands",
  );
  assert.match(
    theaterApiSrc,
    /export interface TheaterPersonaAnalyzerTask[\s\S]{0,1600}export interface TheaterPersonaAnalyzerConfig[\s\S]{0,1600}export interface TheaterPersonaDossierEntry[\s\S]*?export function resolveActiveBranchPersonaState/,
    "theaterApi.ts must export Persona Analyzer structs and branch ancestry resolver",
  );
  assert.match(
    personaPanelSrc,
    /启用意识引擎[\s\S]*?consciousness-mode-switcher[\s\S]*?@D2 保护 KV 缓存[\s\S]*?机械去八股[\s\S]*?粘贴 RUBY JSON[\s\S]*?导出配置/,
    "TheaterPersonaAnalyzerPanel must expose enable switch, 3-mode switcher, @D2 cache guard, anti-cliche toggle, and RUBY JSON import/export",
  );
  assert.ok(
    !forbiddenPlaybackGlyphRe.test(personaPanelSrc),
    "TheaterPersonaAnalyzerPanel must not use crude Unicode playback symbols",
  );
  assert.match(
    consciousnessDrawerSrc,
    /data-testid="consciousness-drawer"[\s\S]*<TheaterPersonaAnalyzerPanel/,
    "TheaterConsciousnessDrawer must render standalone Consciousness drawer backed by TheaterPersonaAnalyzerPanel",
  );
  assert.doesNotMatch(
    notesDrawerSrc,
    /<TheaterPersonaAnalyzerPanel/,
    "TheaterNotesDrawer must no longer embed TheaterPersonaAnalyzerPanel after extraction to TheaterConsciousnessDrawer",
  );
  assert.match(
    eventStreamSrc,
    /persona_analyzer_updated[\s\S]{0,120}theater-persona-analyzer-updated/,
    "useTheaterEventStream must handle persona_analyzer_updated / theater-persona-analyzer-updated background events",
  );
  assert.doesNotMatch(
    windowSrc,
    /safeListen<[\s\S]{0,200}"theater-persona-analyzer-updated"/,
    "TheaterWindow must not keep a duplicate theater-persona-analyzer-updated safeListen subscriber",
  );
  assert.match(
    topBarSrc,
    /data-testid="persona-analyzer-running-dot"[\s\S]*?data-testid="consciousness-enabled-dot"|data-testid="consciousness-enabled-dot"[\s\S]*?data-testid="persona-analyzer-running-dot"/,
    "TheaterTopBar must render enabled steady dot and running pulsing micro-dot beside 意识",
  );

  // 36. Dual-Track Parallel GPU Prefetch Queue & Dual-Buffered Gapless <audio> Handoff (#212)
  assert.match(
    readerHookSrc,
    /const gpuPrefetchRunningRef = useRef\(false\);[\s\S]{0,300}const activeGpuPromiseRef = useRef/,
    "useTheaterReader must enforce strictly-serial GPU prefetch concurrency via gpuPrefetchRunningRef & activeGpuPromiseRef",
  );
  assert.match(
    readerHookSrc,
    /const pumpGpuPrefetchQueue = useCallback[\s\S]{0,700}curFrom \+ 7[\s\S]{0,200}candidates\.length < 3/,
    "pumpGpuPrefetchQueue must scan ahead 6 segments and warm up to 3 upcoming IndexTTS-2.5 segments serially",
  );
  assert.match(
    readerHookSrc,
    /const preloadedAudioRef = useRef<\{[\s\S]{0,120}audio:\s*HTMLAudioElement;[\s\S]{0,2000}const clearPreloadedAudio = useCallback/,
    "useTheaterReader must manage dual-buffered standby <audio> via preloadedAudioRef & clearPreloadedAudio",
  );
  assert.match(
    readerHookSrc,
    /nextAudio\.preload = "auto";[\s\S]{0,160}preloadedAudioRef\.current = \{ segId, wavPath, audio: nextAudio \}/,
    "preloadStandbyAudio must eagerly decode next segment's <audio> with preload='auto'",
  );

  // 37. Zero-Eval Script CG Gallery Extractor, Inline [cg:...] Parser & Card Gallery Indexer
  {
    const scriptCgGalleryPath = join(webRoot, "src", "UI", "Theater", "scriptCgGallery.ts");
    const cardGalleryPath = join(webRoot, "src", "UI", "Theater", "cardGallery.ts");
    const styledRunPath = join(webRoot, "src", "UI", "Theater", "TheaterStyledRun.tsx");
    const galleryCacheHookPath = join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterGalleryCache.ts");
    const renderPrimitivesPath = join(webRoot, "src", "UI", "Theater", "renderers", "theaterRenderPrimitives.tsx");

    const transpiledScriptCg = ts.transpileModule(readFileSync(scriptCgGalleryPath, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
    }).outputText;
    const outScriptCgPath = join(tempDir, "scriptCgGallery.mjs");
    writeFileSync(outScriptCgPath, transpiledScriptCg, "utf8");

    writeFileSync(
      join(tempDir, "tauriCoreStub.mjs"),
      "export const convertFileSrc = (p) => `asset://local/${p}`;\n",
      "utf8",
    );
    const transpiledCardGallery = ts
      .transpileModule(readFileSync(cardGalleryPath, "utf8"), {
        compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
      })
      .outputText.replace('from "@tauri-apps/api/core"', 'from "./tauriCoreStub.mjs"')
      .replace('from "./scriptCgGallery"', 'from "./scriptCgGallery.mjs"');
    const outCardGalleryPath = join(tempDir, "cardGallery.mjs");
    writeFileSync(outCardGalleryPath, transpiledCardGallery, "utf8");

    const scriptCgMod = await import(`${pathToFileURL(outScriptCgPath).href}?t=${Date.now()}`);
    const cardGalleryMod = await import(`${pathToFileURL(outCardGalleryPath).href}?t=${Date.now()}`);

    const mockCgCard = {
      id: "card_cg_test",
      name: "测试图库卡",
      firstMes: "",
      alternateGreetings: [],
      lorebook: [],
      regexScripts: [],
      expressionSprites: {},
      tavernHelperScripts: [
        {
          id: "script_gallery_v2",
          name: "图库与立绘联动脚本",
          enabled: true,
          content: `(() => {
            const GALLERY = {
              林岚: {
                shortName: '干妈',
                title: '市委大权在握的女市长',
                accent: '#d97a72',
                poses: {
                  立绘: ['https://thumbs4.imgbox.com/aa/bb/linlan_01_t.png'],
                  背后位骑乘: [
                    'https://thumbs4.imgbox.com/cc/dd/linlan_ride_01_t.png',
                    'https://thumbs4.imgbox.com/ee/ff/linlan_ride_02_t.png',
                  ],
                },
              },
            };
            const CHAR_ALIASES = { 干妈: '林岚', 林市长: '林岚' };
            const POSE_ALIASES = { 背骑: '背后位骑乘' };
            window.parent.document.querySelectorAll('.mes_text');
          })();`,
        },
      ],
    };

    const cgIndex = scriptCgMod.extractScriptCgGalleryFromCard(mockCgCard);
    assert.ok(cgIndex, "extractScriptCgGalleryFromCard must parse static GALLERY object without eval");
    assert.equal(cgIndex.allAssets.length, 3, "must index all 3 unique gallery URLs");

    const resolvedCarousel = scriptCgMod.resolveScriptCgTag(
      "干妈_背后位骑乘#轮播|背靠绒布墙洞盲目坐吞的女市长",
      cgIndex,
    );
    assert.ok(resolvedCarousel, "resolveScriptCgTag must resolve alias + pose + layout + caption");
    assert.equal(resolvedCarousel.charKey, "林岚");
    assert.equal(resolvedCarousel.poseKey, "背后位骑乘");
    assert.equal(resolvedCarousel.layout, "carousel");
    assert.equal(resolvedCarousel.note, "背靠绒布墙洞盲目坐吞的女市长");
    assert.equal(resolvedCarousel.urls.length, 2);

    const resolvedDual = scriptCgMod.resolveScriptCgTag("林市长/背骑#双图|并列预览", cgIndex);
    assert.ok(resolvedDual, "resolveScriptCgTag must resolve secondary char/pose aliases & dual layout");
    assert.equal(resolvedDual.charKey, "林岚");
    assert.equal(resolvedDual.poseKey, "背后位骑乘");
    assert.equal(resolvedDual.layout, "dual");

    const cgRuns = rich.parseTheaterInlineRuns(
      "一段正文\n\n[cg:干妈_背后位骑乘#轮播|背靠绒布墙洞盲目坐吞的女市长]",
    );
    const cgTokenRun = cgRuns.find((r) => r.scriptCgTag);
    assert.ok(cgTokenRun, "parseTheaterInlineRuns must tokenize [cg:...] into a scriptCgTag run");
    assert.equal(cgTokenRun.text, "", "scriptCgTag run must keep empty text for atomic visual reveal");
    assert.equal(
      cgTokenRun.scriptCgTag.body,
      "干妈_背后位骑乘#轮播|背靠绒布墙洞盲目坐吞的女市长",
    );

    const collectedGallery = cardGalleryMod.collectCardGalleryItems({
      card: mockCgCard,
      session: {
        id: "sess_cg",
        turns: [
          {
            id: "t1",
            role: "stage",
            rawOutput: "[cg:干妈_背后位骑乘#轮播|背靠绒布墙洞盲目坐吞的女市长]",
            beats: [],
          },
        ],
      },
      localScan: null,
    });
    assert.equal(
      collectedGallery.filter((i) => i.source === "card_assets").length,
      3,
      "collectCardGalleryItems must expose all script GALLERY assets under card_assets",
    );
    assert.equal(
      collectedGallery.filter((i) => i.source === "session_unlocked").length,
      2,
      "collectCardGalleryItems must unlock resolved [cg:...] URLs from active session turns",
    );

    const styledRunCgSrc = readFileSync(styledRunPath, "utf8");
    const galleryCacheHookSrc = readFileSync(galleryCacheHookPath, "utf8");
    const renderPrimitivesSrc = readFileSync(renderPrimitivesPath, "utf8");
    assert.match(
      styledRunCgSrc,
      /const ScriptCgImageSlot[\s\S]*?referrerPolicy="no-referrer"[\s\S]*?const TheaterScriptCgCard[\s\S]*?if \(run\.scriptCgTag\)/,
      "TheaterStyledRun must render TheaterScriptCgCard with no-referrer for scriptCgTag runs",
    );
    assert.match(
      galleryCacheHookSrc,
      /setActiveScriptCgGalleryForCard\(activeCard\)/,
      "useTheaterGalleryCache must sync activeCard into the script CG gallery store",
    );
    assert.match(
      renderPrimitivesSrc,
      /r\.isLineBreak \|\| r\.inlineImage \|\| r\.scriptCgTag \? 1 : r\.text\.length/,
      "TheaterInkBleedText must count atomic inlineImage/scriptCgTag runs as 1 char so standalone CG beats render immediately",
    );
  }

  // 38. Adaptive/Dark Dialogue Highlight & Zero-Eval Card Prose Color Extraction
  {
    const tokensPath = join(webRoot, "src", "Sandbox", "themeTokens.ts");
    const accentExtractorPath = join(webRoot, "src", "UI", "Theater", "cardAccentExtractor.ts");
    const typographyPath = join(webRoot, "src", "UI", "Theater", "theaterTypography.ts");
    const transpiledThemeTokens = ts.transpileModule(readFileSync(tokensPath, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
    }).outputText;
    writeFileSync(join(tempDir, "themeTokens.mjs"), transpiledThemeTokens, "utf8");

    const transpiledAccentExtractor = ts
      .transpileModule(readFileSync(accentExtractorPath, "utf8"), {
        compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
      })
      .outputText.replace('from "../../Sandbox/themeTokens"', 'from "./themeTokens.mjs"');
    const outAccentExtractorPath = join(tempDir, "cardAccentExtractor.mjs");
    writeFileSync(outAccentExtractorPath, transpiledAccentExtractor, "utf8");

    const transpiledTypography = ts
      .transpileModule(readFileSync(typographyPath, "utf8"), {
        compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
      })
      .outputText.replace('from "./cardAccentExtractor"', 'from "./cardAccentExtractor.mjs"');
    const outTypographyPath = join(tempDir, "theaterTypography.mjs");
    writeFileSync(outTypographyPath, transpiledTypography, "utf8");

    const accentMod = await import(`${pathToFileURL(outAccentExtractorPath).href}?t=${Date.now()}`);
    const typoMod = await import(`${pathToFileURL(outTypographyPath).href}?t=${Date.now()}`);

    const proseColors = accentMod.extractProseColorsFromCardScripts([
      {
        enabled: true,
        content: `
          #chat .mes .mes_text strong,
          #chat .mes .mes_text b,
          #chat .mes .mes_text q {
            color: #ff7a9c !important;
            font-weight: 700 !important;
          }
          #chat .mes .mes_text p > em {
            color: #f3dce6 !important;
          }
        `,
      },
    ]);
    assert.equal(proseColors.dialogueHex, "#ff7a9c", "must extract .mes_text q dialogue color statically");
    assert.equal(proseColors.actionHex, "#f3dce6", "must extract .mes_text p > em action color statically");

    const defaultTypo = typoMod.createDefaultTypographyConfig();
    const darkWithProse = typoMod.resolveEffectiveTavernTypography({
      typography: defaultTypo,
      stageTheme: "adaptive",
      cardAccent: {
        accentHex: "#9CA3AF",
        accentInkHex: "#E5E7EB",
        tintRgba: "rgba(255,255,255,0.05)",
        borderRgba: "rgba(148,163,184,0.24)",
        isDarkCard: true,
        dialogueHex: "#ff7a9c",
        actionHex: "#f3dce6",
      },
    });
    assert.notEqual(
      darkWithProse.roles.dialogue.color.toLowerCase(),
      darkWithProse.roles.narration.color.toLowerCase(),
      "dark stage dialogue color must remain unmistakably distinct from narration",
    );
    assert.notEqual(
      darkWithProse.roles.dialogue.color.toLowerCase(),
      "#f3f4f6",
      "dark stage dialogue must not fall back to neutral gray #f3f4f6",
    );

    const darkNeutralFallback = typoMod.resolveEffectiveTavernTypography({
      typography: defaultTypo,
      stageTheme: "nocturne",
      cardAccent: accentMod.createNeutralCardAccentPalette(true),
    });
    assert.notEqual(
      darkNeutralFallback.roles.dialogue.color.toLowerCase(),
      "#f3f4f6",
      "nocturne neutral fallback must still render chromatic dialogue adapted from user palette",
    );
    assert.notEqual(
      darkNeutralFallback.roles.dialogue.color.toLowerCase(),
      darkNeutralFallback.roles.narration.color.toLowerCase(),
    );

    // Bold-wrapped Markdown dialogue (`**“...”**` / `**「...」**`) must classify as `dialogue`, not `narration`.
    const boldDialogueRuns = rich.parseTheaterInlineRuns(
      "**“幽幽，多吃点排骨。”**\n\n**「谢谢伯母，您也吃。」**",
    );
    const boldCurly = boldDialogueRuns.find((r) => r.text.includes("多吃点排骨"));
    const boldCorner = boldDialogueRuns.find((r) => r.text.includes("谢谢伯母"));
    assert.ok(boldCurly && boldCurly.semantic === "dialogue" && boldCurly.bold, "bold curly-quoted dialogue must emit semantic='dialogue' + bold");
    assert.ok(boldCorner && boldCorner.semantic === "dialogue" && boldCorner.bold, "bold corner-quoted dialogue must emit semantic='dialogue' + bold");
  }

  // 39. Chained-Regex Nested Widget Sentinel Expansion, Script Autoplay/Button API, Opener Player Name & DeepSeek DSML Stripping
  {
    const chainedPrepared = tavernPipeline.prepareTavernCompatPageContent({
      rawSource: "<panel><card>宿主属性A</card><card>宿主属性B</card></panel>",
      scripts: [
        {
          id: "rx_child",
          name: "01_子卡片",
          enabled: true,
          markdownOnly: true,
          findRegex: "/<card>([\\s\\S]*?)<\\/card>/g",
          replaceString: "<div class=\"sub-card\" style=\"color:#0f0\">$1</div>",
        },
        {
          id: "rx_parent",
          name: "02_主面板",
          enabled: true,
          markdownOnly: true,
          findRegex: "/<panel>([\\s\\S]*?)<\\/panel>/g",
          replaceString: "<div class=\"main-panel\" style=\"padding:8px\">$1</div>",
        },
      ],
    });
    assert.equal(
      chainedPrepared.inlineWidgets.length,
      1,
      "consumed child widgets wrapped by a later regex must not remain as orphan inlineWidgets",
    );
    assert.ok(
      !chainedPrepared.inlineWidgets[0].html.includes("@@ELAINA_TAVERN_WIDGET_"),
      "outer regex widget HTML must expand nested @@ELAINA_TAVERN_WIDGET_N@@ sentinels",
    );
    assert.ok(
      chainedPrepared.inlineWidgets[0].html.includes("宿主属性A") &&
        chainedPrepared.inlineWidgets[0].html.includes("宿主属性B"),
      "expanded outer widget HTML must preserve all nested child widget contents",
    );

    const dsmlCleaned = rich.stripRawVariableUpdateBlocks(
      '<｜DSML｜calls>\n<｜DSML｜invoke name="game_content" string="true">\n电梯在三十四层停下。\n</｜DSML｜invoke>\n</｜DSML｜calls>',
    );
    assert.ok(!dsmlCleaned.includes("DSML"), "stripRawVariableUpdateBlocks must strip leaked DeepSeek DSML tags");
    assert.ok(dsmlCleaned.includes("电梯在三十四层停下。"), "DSML stripping must preserve inner narrative prose");

    const bridgeSrc = readFileSync(join(webRoot, "src", "Sandbox", "tavernBridge.ts"), "utf8");
    const sessionHostSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterSessionScriptHost.tsx"), "utf8");
    const htmlWidgetSrc = readFileSync(theaterHtmlWidgetPath, "utf8");
    assert.match(
      bridgeSrc,
      /win\.appendInexistentScriptButtons = appendInexistentScriptButtons/,
      "tavernBridge must expose appendInexistentScriptButtons globally and in scoped script bridge",
    );
    assert.match(
      bridgeSrc,
      /seed\.personaName = explicitUserName/,
      "createChatMessages must forward custom player name and sync seed.personaName",
    );
    assert.match(
      sessionHostSrc,
      /var appendInexistentScriptButtons = __scoped \? __scoped\.appendInexistentScriptButtons/,
      "TheaterSessionScriptHost must bind scoped appendInexistentScriptButtons for each script",
    );
    assert.match(
      htmlWidgetSrc,
      /allow="autoplay"/,
      "TheaterHtmlWidget iframe must declare allow='autoplay' so cross-iframe BGM controls can play audio",
    );
  }

  // 40. Meowssiah Auxiliary DSML/Options Filtering, MVU Epoch Timestamp Formatting & Compact Thinking Pill
  {
    const meowDsmlSample = [
      "<｜DSML｜calls>",
      '<｜DSML｜invoke name="soliumbra_reply">',
      '<｜DSML｜parameter name="think_nya" string="true">先梳理世界观与视角限制，确保人物小动作自然。</｜DSML｜parameter>',
      '<｜DSML｜parameter name="game_content" string="true">',
      "玉筒的青色光晕还悬在两人之间。",
      "<options>",
      "🥺 把脸在她颈窝里又蹭了蹭，闷闷地说“没事”。",
      "😊 抬起头，迎着她的视线慢慢开口。",
      "</options>",
      "</｜DSML｜parameter>",
      '<｜DSML｜parameter name="summary_nya" string="true">【时空与在场】洞府藏书阁最深处，深夜。</｜DSML｜parameter>',
      '<｜DSML｜parameter name="after_nya" string="true">对了，本喵特意没让她发现，小鱼干记得备着喵！🐟</｜DSML｜parameter>',
      "</｜DSML｜invoke>",
      "</｜DSML｜calls>",
    ].join("\n");

    const cleanedDsml = rich.stripRawVariableUpdateBlocks(meowDsmlSample);
    assert.ok(cleanedDsml.includes("玉筒的青色光晕"), "DSML strip must keep game_content prose");
    assert.ok(!cleanedDsml.includes("【时空与在场】"), "DSML strip must drop summary_nya parameter");
    assert.ok(!cleanedDsml.includes("小鱼干"), "DSML strip must drop after_nya parameter");
    assert.ok(!cleanedDsml.includes("先梳理世界观"), "DSML strip must drop think_nya parameter");

    const preparedMeow = tavernPipeline.prepareTavernCompatPageContent({
      rawSource: meowDsmlSample,
      scripts: [],
      statData: null,
      userName: "龙傲天",
      charName: "苏晚照",
    });
    assert.equal(preparedMeow.nativeSparks?.length, 2, "Meowssiah <options> lines must be harvested into nativeSparks");
    assert.ok(
      !preparedMeow.prose.includes("把脸在她颈窝里") && !preparedMeow.prose.includes("<options>"),
      "harvested <options> block must be stripped from narrative prose",
    );
    assert.ok(
      !preparedMeow.prose.includes("【时空与在场】") && !preparedMeow.prose.includes("小鱼干"),
      "auxiliary summary_nya/after_nya content must not leak into tavern_compat prose",
    );

    const mvuEpochBlocks = rich.convertStatDataToStatusBlocks({
      世界状态: {
        当前时间: 1722500000000,
        灵气浓度: 65,
      },
      苏晚照: {
        堕落值: 15,
        堕落事件记录: {
          "1722400000000-发现玉筒": {
            事件类型: "契约影响",
            描述: "儿子在藏书阁发现先祖玉筒",
            时间戳: 1722400000000,
            堕落值变化: 0,
            契约强度变化: 10,
          },
        },
      },
    });
    const worldBlock = mvuEpochBlocks.find((b) => b.title === "世界状态");
    assert.ok(worldBlock, "must emit 世界状态 block");
    const timeItem = worldBlock.fields.find((it) => it.key === "当前时间");
    assert.ok(
      timeItem && timeItem.kind === "badge" && /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}$/.test(timeItem.value),
      `13-digit Unix ms timestamp must format to YYYY-MM-DD HH:mm, got: ${JSON.stringify(timeItem)}`,
    );
    const charBlock = mvuEpochBlocks.find((b) => b.title === "苏晚照");
    assert.ok(charBlock, "must emit 苏晚照 block");
    const eventItems = charBlock.fields.filter((it) => it.key.includes("发现玉筒"));
    assert.equal(
      eventItems.length,
      1,
      `nested event record must condense into 1 readable entry instead of 5 exploded rows, got ${eventItems.length}`,
    );
    assert.ok(
      !eventItems[0].key.includes("1722400000000") && eventItems[0].kind === "text" && eventItems[0].value.includes("契约影响"),
      `condensed event record must strip raw ms prefix and summarize fields, got: ${JSON.stringify(eventItems[0])}`,
    );

    const stageSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterManuscriptStage.tsx"), "utf8");
    const grimoireSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "renderers", "GrimoirePageRenderer.tsx"), "utf8");
    assert.match(
      stageSrc,
      /思绪折页 · \$\{p\.effectiveThinkingText!\.length\} 字/,
      "TheaterManuscriptStage must render compact pill for collapsed thinking foldout",
    );
    const turnBlocksSrc40 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "renderers", "theaterTurnBlocks.tsx"),
      "utf8",
    );
    assert.match(
      grimoireSrc,
      /<TheaterReaderParagraphShell[\s\S]*?paragraphClassName=\{`theater-manuscript-para/,
      "GrimoirePageRenderer must pass theater-manuscript-para into TheaterReaderParagraphShell",
    );
    assert.match(
      turnBlocksSrc40,
      /<div\s+data-reader-para=\{paragraphIndex\}[\s\S]*?theater-para-read-btn[\s\S]*?<p\s+className=\{paragraphClassName\}>/,
      "TheaterReaderParagraphShell must place .theater-para-read-btn outside <p> so ::first-letter drop-cap is unaffected",
    );
  }

  // 41. #226 Android mobile shell, offline pure-TS SVG QR encoder & TheaterSyncModal contracts
  {
    const qrTsPath = join(webRoot, "src", "UI", "Theater", "utils", "miniQrSvg.ts");
    const qrJsOut = join(tempDir, "miniQrSvg.mjs");
    const qrCode = ts.transpileModule(readFileSync(qrTsPath, "utf8"), {
      compilerOptions: {
        target: ts.ScriptTarget.ES2022,
        module: ts.ModuleKind.ESNext,
      },
    }).outputText;
    writeFileSync(qrJsOut, qrCode, "utf8");
    const qrMod = await import(`${pathToFileURL(qrJsOut).href}?v=1`);

    const pairingUri =
      "elaina-sync://pair?url=http%3A%2F%2F192.168.1.88%3A17865&token=0123456789abcdef0123456789abcdef";
    const matrix = qrMod.encodeQrMatrix(pairingUri, "M");
    assert.ok(
      matrix.version >= 1 && matrix.version <= 10,
      `QR version must be in 1..10, got ${matrix.version}`,
    );
    assert.equal(
      matrix.size,
      17 + 4 * matrix.version,
      `QR size must equal 17 + 4*version (${17 + 4 * matrix.version}), got ${matrix.size}`,
    );
    assert.equal(matrix.modules.length, matrix.size);
    assert.equal(
      matrix.modules[4 * matrix.version + 9][8],
      true,
      "QR dark module at (4*version + 9, 8) must be true",
    );

    // Verify all 3 finder patterns (7x7 outer ring dark, 5x5 inner ring light, 3x3 center dark)
    const verifyFinder = (r0, c0, label) => {
      for (let dr = 0; dr < 7; dr++) {
        for (let dc = 0; dc < 7; dc++) {
          const onOuter = dr === 0 || dr === 6 || dc === 0 || dc === 6;
          const onCore = dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4;
          const expected = onOuter || onCore;
          assert.equal(
            matrix.modules[r0 + dr][c0 + dc],
            expected,
            `QR finder ${label} mismatch at (${dr},${dc})`,
          );
        }
      }
    };
    verifyFinder(0, 0, "TL");
    verifyFinder(0, matrix.size - 7, "TR");
    verifyFinder(matrix.size - 7, 0, "BL");

    // Verify alternating timing patterns along row 6 and col 6
    for (let i = 8; i < matrix.size - 8; i++) {
      assert.equal(
        matrix.modules[6][i],
        i % 2 === 0,
        `QR horizontal timing mismatch at col ${i}`,
      );
      assert.equal(
        matrix.modules[i][6],
        i % 2 === 0,
        `QR vertical timing mismatch at row ${i}`,
      );
    }

    const svgStr = qrMod.renderQrSvgString(pairingUri, { ecLevel: "M", quietZone: 4 });
    assert.ok(
      svgStr.includes("<svg ") &&
        svgStr.includes('shape-rendering="crispEdges"') &&
        svgStr.includes('<path d="M'),
      "renderQrSvgString must emit crispEdges SVG with non-empty path",
    );

    const mobileUtilSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "utils", "mobileRuntime.ts"),
      "utf8",
    );
    const appSrc = readFileSync(join(webRoot, "src", "App.tsx"), "utf8");
    const syncModalSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterSyncModal.tsx"),
      "utf8",
    );
    const topBarSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterTopBar.tsx"), "utf8");
    const winSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterWindow.tsx"), "utf8");
    const bridgeHostSrc = readFileSync(
      join(webRoot, "src", "Service", "theaterBridgeHost.ts"),
      "utf8",
    );
    const htmlWidgetSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterHtmlWidget.tsx"),
      "utf8",
    );
    const sessionStoreSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "stores", "theaterSessionStore.ts"),
      "utf8",
    );
    const theaterApiSrc = readFileSync(
      join(webRoot, "src", "Service", "theaterApi.ts"),
      "utf8",
    );

    assert.match(mobileUtilSrc, /export function isTheaterMobileRuntime\b/);
    assert.match(mobileUtilSrc, /export function useIsCompactViewport\b/);
    assert.match(appSrc, /data-theater-mobile-root="1"/);
    assert.match(appSrc, /h-\[100dvh\]/);
    assert.match(syncModalSrc, /export function parseElainaSyncPairingUri\b/);
    assert.match(syncModalSrc, /data-testid="sync-qr-svg"/);
    assert.ok(
      !/[▶⏸⏹🔊⏭⏮]/.test(syncModalSrc),
      "TheaterSyncModal must not use crude Unicode playback symbols",
    );
    assert.match(topBarSrc, /data-testid="topbar-sync-btn"/);
    assert.match(topBarSrc, /data-testid="topbar-pc-status-dot"/);
    assert.match(topBarSrc, /data-testid="mobile-menu-btn"/);
    assert.match(sessionStoreSrc, /export function selectCanUseTts\b/);
    assert.match(theaterApiSrc, /\bpingSyncPeer\b/);
    assert.match(winSrc, /data-mobile-runtime=\{isMobileRuntime \? "1" : "0"\}/);
    assert.match(winSrc, /data-testid="mobile-onboarding-banner"/);
    assert.match(winSrc, /onToggleReadPage=\{!canUseTts \? undefined : theaterReader\.startPage\}/);
    assert.match(winSrc, /canUseTts && \(\s*<TheaterReaderBar/);
    assert.match(winSrc, /if \(except !== "sync"\)[\s\S]{0,120}setSyncOpen\(false\);/);
    assert.match(bridgeHostSrc, /__ELAINA_MOBILE__/);
    assert.match(htmlWidgetSrc, /overflow-x-auto/);
  }

  // 42. Plans A/B/C: Theater Viewport, Window Geometry, Shadow DOM CSS Scoping, Auto Light-Frontend & Multi-Status
  {
    // 42a. Executable unit tests on TheaterLightShadowWidget CSS scoping & vh rewriting (transpiled in tempDir)
    const shadowWidgetPath = join(webRoot, "src", "UI", "Theater", "renderers", "TheaterLightShadowWidget.tsx");
    const shadowWidgetSrc = readFileSync(shadowWidgetPath, "utf8");
    const shadowExportedSrc =
      shadowWidgetSrc +
      "\nexport { rewriteShadowCssSelectorsAndVh as __testRewriteShadowCss, rewriteShadowVhInDeclarations as __testRewriteShadowVh };\n";
    writeFileSync(join(tempDir, "react.mjs"), "export default { memo: (c) => c, createElement: () => null }; export const memo=(c)=>c; export const useEffect=()=>{}; export const useMemo=(f)=>f(); export const useCallback=(f)=>f; export const useRef=(v)=>({current:v}); export const useState=(v)=>[v,()=>{}];\n", "utf8");
    writeFileSync(join(tempDir, "themeTokens.mjs"), "export function buildSmartThemeCssBlock(){return '';} export function resolveSmartThemeTokens(){return {vars:{}};}\n", "utf8");
    writeFileSync(
      join(tempDir, "cardGallery.mjs"),
      "export function dispatchAutoCacheGalleryImage(){} export function dispatchOpenTheaterLightbox(){} export function getActiveLocalGalleryCardId(){return null;} export function getLocalGalleryVersion(){return 0;} export function resolveLocalGalleryOverride(){return null;} export function subscribeLocalGalleryChanges(){return ()=>{};}\n",
      "utf8",
    );
    writeFileSync(
      join(tempDir, "theaterMediaProxy.mjs"),
      "export function isTheaterProxyUrl(){return false;} export function isTheaterSandboxAssetUrl(){return false;} export function resolveTheaterImageUrl(u){return u;} export function rewriteCssUrlsForTheaterMedia(c){return c;} export function stripInternalRetryParams(u){return u;}\n",
      "utf8",
    );
    const sharedMarkdownCssPath = join(
      webRoot,
      "src",
      "UI",
      "Theater",
      "renderers",
      "sharedMarkdownCss.ts",
    );
    const sharedMarkdownCssTranspiled = ts.transpileModule(
      readFileSync(sharedMarkdownCssPath, "utf8"),
      {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      },
    ).outputText;
    writeFileSync(join(tempDir, "sharedMarkdownCss.mjs"), sharedMarkdownCssTranspiled, "utf8");
    const shadowTranspiled = ts
      .transpileModule(shadowExportedSrc, {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          jsx: ts.JsxEmit.React,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText
      .replaceAll('from "react"', 'from "./react.mjs"')
      .replaceAll('from "../../../Sandbox/themeTokens"', 'from "./themeTokens.mjs"')
      .replaceAll('from "../cardGallery"', 'from "./cardGallery.mjs"')
      .replaceAll('from "../../../Service/theaterMediaProxy"', 'from "./theaterMediaProxy.mjs"')
      .replaceAll('from "./tavernCompatPipeline"', 'from "./tavernCompatPipeline.mjs"')
      .replaceAll('from "./sharedMarkdownCss"', 'from "./sharedMarkdownCss.mjs"');
    const outShadowPath = join(tempDir, "TheaterLightShadowWidget.mjs");
    writeFileSync(outShadowPath, shadowTranspiled, "utf8");
    const shadowMod = await import(`${pathToFileURL(outShadowPath).href}?t=${Date.now()}`);

    const sampleCss = [
      ':root { --accent: #c89b3c; --panel-h: 85vh; }',
      ':root[data-theme="dark"] { --accent: #f0d070; }',
      'html, body { margin: 0; min-height: 100vh; display: flex; }',
      '.body-wrap, #html-box, [data-body="html"] { flex-basis: 50vh; grid-template-rows: 20vh 1fr; }',
      '@keyframes slideIn { from { transform: translateY(100vh); } to { transform: translateY(0); } }',
    ].join("\n");
    const rewrittenShadow = shadowMod.__testRewriteShadowCss(sampleCss);
    assert.ok(rewrittenShadow.includes(":host { --accent: #c89b3c;"), `Plain :root must remap to :host, got: ${rewrittenShadow}`);
    assert.ok(rewrittenShadow.includes(".elaina-shadow-light-root[data-theme=\"dark\"]"), `Qualified :root[data-theme] must remap to .elaina-shadow-light-root, got: ${rewrittenShadow}`);
    assert.ok(rewrittenShadow.includes(":host, .elaina-shadow-light-root { margin: 0;"), `html, body must remap to :host, .elaina-shadow-light-root, got: ${rewrittenShadow}`);
    assert.ok(rewrittenShadow.includes(".body-wrap, #html-box, [data-body=\"html\"]"), `Class/ID/attribute selectors containing html/body must stay untouched, got: ${rewrittenShadow}`);
    assert.ok(rewrittenShadow.includes("var(--elaina-stage-vh, 680px)"), `100vh must rewrite to --elaina-stage-vh, got: ${rewrittenShadow}`);
    assert.ok(rewrittenShadow.includes("--panel-h: calc(var(--elaina-stage-vh, 680px) * 0.85)"), `CSS custom property vh must rewrite, got: ${rewrittenShadow}`);
    assert.ok(rewrittenShadow.includes("flex-basis: calc(var(--elaina-stage-vh, 680px) * 0.5)"), `flex-basis vh must rewrite, got: ${rewrittenShadow}`);
    assert.ok(rewrittenShadow.includes("translateY(100vh)"), `@keyframes vh must stay intact, got: ${rewrittenShadow}`);

    // 42b. Executable Auto inline-styled light-frontend detection (positive & negative plain-text cases)
    const inlineStyledLightCard = {
      firstMes:
        '她推开木门。\n<details class="ntr-hp-card" style="display:block;width:100%;padding:10px;border-radius:12px;border:1px solid #999;background:rgba(0,0,0,.1)"><summary style="font-weight:700">隐藏档案</summary><div style="display:flex;gap:8px"><span>好感：65</span></div></details>',
      alternateGreetings: [],
      regexScripts: [],
    };
    const inlineTableLightCard = {
      firstMes: '战况简报：\n<table><tr><td>项目</td><td>数值</td></tr><tr><td>生命</td><td>100</td></tr></table>',
      alternateGreetings: [],
      regexScripts: [],
    };
    const inlineRegexLightCard = {
      firstMes: "平静的午后。",
      alternateGreetings: [],
      regexScripts: [
        {
          id: "rx_inline_card",
          name: "隐藏剧情折叠卡",
          enabled: true,
          markdownOnly: true,
          promptOnly: false,
          placement: ["ai_output"],
          findRegex: "/<secret>([\\s\\S]*?)<\\/secret>/gi",
          replaceString:
            '<div style="display:grid;grid-template-columns:1fr 1fr;padding:12px;border:1px solid #aaa;border-radius:10px">$1</div>',
        },
      ],
    };
    const plainWithSimpleSpanCard = {
      firstMes: '她低声道：<span style="color:#a0522d">「别回头。」</span><b>脚步声</b>渐渐远去。',
      alternateGreetings: [],
      regexScripts: [],
    };
    const plainWithBareDetailsCard = {
      firstMes: "雨停了。\n<details><summary>状态记录</summary>\n体力：90/100\n</details>",
      alternateGreetings: [],
      regexScripts: [],
    };
    assert.equal(
      api.resolveTheaterRenderPipeline({ preferredMode: "auto", card: inlineStyledLightCard, turnRawOutput: inlineStyledLightCard.firstMes }),
      "tavern_compat",
      "Inline-styled block light-frontend card must auto-route to tavern_compat",
    );
    assert.equal(
      api.resolveTheaterRenderPipeline({ preferredMode: "auto", card: inlineTableLightCard, turnRawOutput: inlineTableLightCard.firstMes }),
      "tavern_compat",
      "Structured HTML table light-frontend card must auto-route to tavern_compat",
    );
    assert.equal(
      api.resolveTheaterRenderPipeline({ preferredMode: "auto", card: inlineRegexLightCard, turnRawOutput: inlineRegexLightCard.firstMes }),
      "tavern_compat",
      "Card with inline-styled grid display regex must auto-route to tavern_compat",
    );
    assert.equal(
      api.resolveTheaterRenderPipeline({ preferredMode: "auto", card: plainWithSimpleSpanCard, turnRawOutput: plainWithSimpleSpanCard.firstMes }),
      "grimoire",
      "Plain prose with simple inline <span>/<b> styling must stay in grimoire",
    );
    assert.equal(
      api.resolveTheaterRenderPipeline({ preferredMode: "auto", card: plainWithBareDetailsCard, turnRawOutput: plainWithBareDetailsCard.firstMes }),
      "grimoire",
      "Plain prose with unstyled bare <details> must stay in grimoire",
    );

    // 42c. Structural contracts for 1024px dock specificity fix, wide modals (1440px), Zen mode & Rust window geometry
    const managedWinSrc = readFileSync(join(webRoot, "src", "Service", "managedWindows.ts"), "utf8");
    const wideModalSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "overlays", "TheaterWideStatusModal.tsx"), "utf8");
    const winManagerRsSrc = readFileSync(join(webRoot, "..", "crates", "tauri", "src", "window_manager.rs"), "utf8");
    const sandboxHostHtmlSrc = readFileSync(join(webRoot, "sandbox", "host.html"), "utf8");

    assert.match(managedWinSrc, /id:\s*"theater"[\s\S]*?width:\s*1440[\s\S]*?height:\s*900/, "managedWindows.ts must raise Theater default size to 1440x900");
    assert.match(
      folioCssSrc,
      /@media\s*\(max-width:\s*1024px\)\s*\{[\s\S]*?\.theater-book-spread\.no-left-folio\.has-status-dock\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\);/,
      "TheaterFolio.css must fix 1024px specificity bug for .no-left-folio.has-status-dock",
    );
    assert.match(folioCssSrc, /\.theater-book-spread\.has-status-dock\.dock-overlay-mode\b/, "TheaterFolio.css must define .dock-overlay-mode");
    assert.match(wideModalSrc, /w-\[min\(1440px,96vw\)\]/, "TheaterWideStatusModal must widen to w-[min(1440px,96vw)]");
    assert.match(tavernSrc, /w-\[min\(1440px,96vw\)\]/, "TavernCompatRenderer expanded inline modal must widen to w-[min(1440px,96vw)]");
    assert.ok(!/statusWidgets\.slice\(0,\s*1\)/.test(tavernSrc), "TavernCompatRenderer must not truncate statusWidgets with .slice(0, 1)");
    assert.ok(!/statusWidgets\.slice\(0,\s*1\)/.test(statusDockSrc), "TheaterStatusDockWing must not truncate statusWidgets with .slice(0, 1)");
    assert.ok(!/statusWidgets\.slice\(0,\s*1\)/.test(wideModalSrc), "TheaterWideStatusModal must not truncate statusWidgets with .slice(0, 1)");
    assert.match(grimoireSrc, /max-h-\[70vh\]/, "GrimoirePageRenderer must raise expanded details cap to max-h-[70vh]");
    assert.match(windowSrc, /--elaina-stage-vh/, "TheaterWindow must publish --elaina-stage-vh from .theater-manuscript-leaf ResizeObserver");
    assert.match(windowSrc, /elaina_theater_status_dock_open_by_card/, "TheaterWindow must persist statusDockOpen per card");
    assert.match(windowSrc, /zenMode/, "TheaterWindow must implement immersive zenMode toggle");
    assert.match(sandboxHostHtmlSrc, /#elaina-sandbox-root\s*\{[\s\S]*?overflow:\s*visible;/, "sandbox/host.html must set #elaina-sandbox-root overflow: visible");
    assert.match(winManagerRsSrc, /fn\s+clamp_size_to_work_area\b/, "window_manager.rs must implement clamp_size_to_work_area");
    assert.match(winManagerRsSrc, /fn\s+sanitize_saved_theater_geometry\b/, "window_manager.rs must implement sanitize_saved_theater_geometry");
    assert.match(winManagerRsSrc, /theater_window_geometry\.json/, "window_manager.rs must persist Theater geometry in app_local_data_dir");
  }

  // 43. Fix Bundles 1 & 2: Grimoire <ruby>/<rt>/<rp>, <tableEdit> stripping, QuickReply & ST Memory Table JSON parsers,
  // preset JSON export & theaterBridgeHost injectPrompts / preset.load / /bgm wiring.
  {
    // 43a. Executable <ruby><rt><rp> preservation in extractTheaterStatusBlocks + plain-run fallback + GrimoirePageRenderer
    const rubySample = "她轻声吟诵<ruby>梵文<rp>(</rp><rt>星辉</rt><rp>)</rp></ruby>与<ruby>卢恩<rt>古咒</rt></ruby>。";
    const rubyExtracted = rich.extractTheaterStatusBlocks(rubySample, "auto", false);
    assert.ok(
      rubyExtracted.prose.includes("<ruby>梵文<rp>(</rp><rt>星辉</rt><rp>)</rp></ruby>") &&
        rubyExtracted.prose.includes("<ruby>卢恩<rt>古咒</rt></ruby>"),
      `extractTheaterStatusBlocks must preserve <ruby>/<rt>/<rp> tags in Grimoire prose, got: ${rubyExtracted.prose}`,
    );
    const rubyRuns = rich.parseTheaterInlineRuns(rubySample);
    const plainJoined = rubyRuns.map((r) => r.text).join("");
    assert.equal(
      plainJoined,
      "她轻声吟诵梵文与卢恩。",
      `parseTheaterInlineRuns must suppress <rp>/<rt> fallback noise in plain runs, got: ${plainJoined}`,
    );
    assert.match(
      grimoireSrc,
      /<TheaterParagraphRichContent\b/,
      "GrimoirePageRenderer must delegate inline ruby/spoiler rich rendering to TheaterParagraphRichContent",
    );
    assert.match(
      turnBlocksSrc,
      /<ruby\b[\s\S]*?<rp>\(<\/rp>[\s\S]*?<rt\b/,
      "TheaterParagraphRichContent in theaterTurnBlocks.tsx must render real <ruby>/<rp>/<rt> markup",
    );

    // 43b. Executable <tableEdit> stripping (closed & streaming unclosed) in theaterRichText.ts
    const tableEditClosed = "钟楼下风声渐止。\n<tableEdit>\n<!--\ninsertRow(0, {0: '伊蕾娜', 1: '88'})\n-->\n</tableEdit>\n她收起了魔杖。";
    const tableEditExtracted = rich.extractTheaterStatusBlocks(tableEditClosed, "auto", false);
    assert.ok(
      !tableEditExtracted.prose.includes("<tableEdit>") &&
        !tableEditExtracted.prose.includes("insertRow") &&
        tableEditExtracted.prose.includes("钟楼下风声渐止") &&
        tableEditExtracted.prose.includes("她收起了魔杖"),
      `Closed <tableEdit> block must be stripped cleanly from prose, got: ${tableEditExtracted.prose}`,
    );
    const tableEditStreaming = "雨滴落下。\n<tableEdit>\ninsertRow(0, {0: '未闭合";
    const tableEditStreamExtracted = rich.extractTheaterStatusBlocks(tableEditStreaming, "auto", false);
    assert.ok(
      !tableEditStreamExtracted.prose.includes("<tableEdit>") && !tableEditStreamExtracted.prose.includes("insertRow"),
      `Unclosed streaming <tableEdit> must be stripped cleanly, got: ${tableEditStreamExtracted.prose}`,
    );

    // 43c. Executable TheaterQuickReplyBar.parseSillyTavernQuickReplyJson
    writeFileSync(join(tempDir, "theaterFoley.mjs"), "export const theaterFoley = { play: () => {} };\n", "utf8");
    const qrBarPath = join(webRoot, "src", "UI", "Theater", "TheaterQuickReplyBar.tsx");
    const qrBarTranspiled = ts
      .transpileModule(readFileSync(qrBarPath, "utf8"), {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          jsx: ts.JsxEmit.React,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText
      .replaceAll('from "react"', 'from "./react.mjs"')
      .replaceAll('from "./theaterFoley"', 'from "./theaterFoley.mjs"');
    const outQrBarPath = join(tempDir, "TheaterQuickReplyBar.mjs");
    writeFileSync(outQrBarPath, qrBarTranspiled, "utf8");
    const qrBarMod = await import(`${pathToFileURL(outQrBarPath).href}?t=${Date.now()}`);
    const parsedQr = qrBarMod.parseSillyTavernQuickReplyJson(
      JSON.stringify({
        name: "酒馆常用快捷集",
        qrList: [
          { label: "推进剧情", message: "/send 继续前进", title: "快速推进", preventAutoExecute: false },
          { label: "填充草稿", message: "她抬头问道：", preventAutoExecute: true },
          { label: "隐藏项", message: "/echo hidden", isHidden: true },
        ],
      }),
    );
    assert.equal(parsedQr.name, "酒馆常用快捷集");
    assert.equal(parsedQr.entries.length, 2, "Hidden QR entry must be skipped when visible entries exist");
    assert.equal(parsedQr.entries[1].preventAutoExecute, true);

    // 43d. Executable TheaterMemoryLedgerPanel.parseStMemoryTemplateJson
    writeFileSync(join(tempDir, "GrimoireControls.mjs"), "export const GrimoireButton = () => null;\n", "utf8");
    const memPanelPath = join(webRoot, "src", "UI", "Theater", "TheaterMemoryLedgerPanel.tsx");
    const memPanelTranspiled = ts
      .transpileModule(readFileSync(memPanelPath, "utf8"), {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          jsx: ts.JsxEmit.React,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText
      .replaceAll('from "react"', 'from "./react.mjs"')
      .replaceAll('from "../Grimoire/GrimoireControls"', 'from "./GrimoireControls.mjs"')
      .replaceAll('from "./theaterFoley"', 'from "./theaterFoley.mjs"');
    const outMemPanelPath = join(tempDir, "TheaterMemoryLedgerPanel.mjs");
    writeFileSync(outMemPanelPath, memPanelTranspiled, "utf8");
    const memPanelMod = await import(`${pathToFileURL(outMemPanelPath).href}?t=${Date.now()}`);
    const parsedMemSheets = memPanelMod.parseStMemoryTemplateJson(
      JSON.stringify({
        sheets: {
          sheet_npc: {
            uid: "npc_1",
            name: "核心人物关系表",
            enable: true,
            content: [
              [null, "姓名", "好感度", "备注"],
              [null, "伊蕾娜", "92", "同行旅伴"],
            ],
          },
          sheet_disabled: {
            name: "停用表",
            enable: false,
            content: [[null, "列"]],
          },
        },
      }),
    );
    assert.equal(parsedMemSheets.length, 1, "Must import enabled ST memory sheet and skip disabled sheet");
    assert.equal(parsedMemSheets[0].name, "核心人物关系表");
    assert.deepEqual(parsedMemSheets[0].columns, ["姓名", "好感度", "备注"]);
    assert.deepEqual(parsedMemSheets[0].rows, [["伊蕾娜", "92", "同行旅伴"]]);

    // 43e. Structural checks for theater_export_preset_json & bridge-host injectPrompts / preset.load / /bgm wiring
    const bridgeHostSrc = readFileSync(join(webRoot, "src", "Service", "theaterBridgeHost.ts"), "utf8");
    const turnRunnerSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterTurnRunner.ts"), "utf8");
    const ambientAudioSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "theaterAmbientAudio.ts"), "utf8");

    assert.match(busSrc, /theater_export_preset_json/, "commandBus must dispatch theater_export_preset_json");
    assert.match(apiSrc, /exportPresetJson/, "theaterApi must expose exportPresetJson");
    assert.match(codexSrc, /导出预设 JSON/, "TheaterCodexView must expose 导出预设 JSON action");
    assert.match(bridgeHostSrc, /setWidgetPromptInjections/, "theaterBridgeHost must expose setWidgetPromptInjections");
    assert.match(bridgeHostSrc, /applyHostPromptInjections/, "theaterBridgeHost must apply widget prompt injections");
    assert.match(bridgeHostSrc, /preset\.load/, "theaterBridgeHost must handle preset.load RPC");
    assert.match(bridgeHostSrc, /applySlashBgmDirective/, "theaterBridgeHost must forward slash bgmDirectives to theaterAmbientAudio");
    assert.match(turnRunnerSrc, /hasHostPromptInjections/, "useTheaterTurnRunner must run prompt injections when widget injections exist");
    assert.match(turnRunnerSrc, /applySlashBgmDirective/, "useTheaterTurnRunner must forward composer /bgm directives");
    assert.match(ambientAudioSrc, /applySlashBgmDirective/, "theaterAmbientAudio must implement applySlashBgmDirective");
    assert.match(ambientAudioSrc, /playSfx/, "theaterAmbientAudio must implement playSfx");
  }

  // 44. Card-Bound Worldbook/Preset Markings & Two-Stage Model Vendor Icon Overhaul
  {
    // 44a. Executable unit tests for two-stage detectModelVendor & formatShortModelName
    const vendorIconsIndexPath = join(webRoot, "src", "assets", "vendor-icons", "index.ts");
    const vendorIconsIndexTranspiled = ts.transpileModule(readFileSync(vendorIconsIndexPath, "utf8"), {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
        importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
      },
    }).outputText;
    const outVendorIconsIndexPath = join(tempDir, "vendorIconsIndex.mjs");
    writeFileSync(outVendorIconsIndexPath, vendorIconsIndexTranspiled, "utf8");

    const vendorLogoPath = join(webRoot, "src", "UI", "Theater", "TheaterVendorLogo.tsx");
    const vendorLogoSrc = readFileSync(vendorLogoPath, "utf8");
    const vendorLogoTranspiled = ts
      .transpileModule(vendorLogoSrc, {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          jsx: ts.JsxEmit.React,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText.replaceAll('from "../../assets/vendor-icons/index"', 'from "./vendorIconsIndex.mjs"');
    const outVendorLogoPath = join(tempDir, "TheaterVendorLogo.mjs");
    writeFileSync(outVendorLogoPath, vendorLogoTranspiled, "utf8");
    const vendorMod = await import(`${pathToFileURL(outVendorLogoPath).href}?t=${Date.now()}`);

    // Model-first beats relay/aggregator provider name
    assert.equal(vendorMod.detectModelVendor("openrouter", "anthropic/claude-sonnet-4"), "anthropic");
    assert.equal(vendorMod.detectModelVendor("openai", "[官max-code-按量计费]gemini-2.5-pro"), "google");
    assert.equal(vendorMod.detectModelVendor("siliconflow", "deepseek-ai/DeepSeek-R1"), "deepseek");
    assert.equal(vendorMod.detectModelVendor("Ortensia", "[Kiro-企业正价]claude-3.7-sonnet"), "anthropic");
    assert.equal(vendorMod.detectModelVendor("Ortensia", "【反代】gpt-5-codex"), "openai");
    // Strict o[134] regex: matches real OpenAI reasoning slugs, rejects studio-o1-v2
    assert.equal(vendorMod.detectModelVendor("relay", "o3-mini"), "openai");
    assert.equal(vendorMod.detectModelVendor("relay", "o4-mini"), "openai");
    assert.equal(vendorMod.detectModelVendor("relay", "o1-preview"), "openai");
    assert.equal(vendorMod.detectModelVendor("relay", "studio-o1-v2"), "generic");
    // Broad model family coverage
    assert.equal(vendorMod.detectModelVendor("relay", "x-ai/grok-4"), "xai");
    assert.equal(vendorMod.detectModelVendor("relay", "moonshotai/kimi-k2"), "moonshot");
    assert.equal(vendorMod.detectModelVendor("relay", "MiniMax-M1"), "minimax");
    assert.equal(vendorMod.detectModelVendor("relay", "doubao-seed-1.6"), "bytedance");
    assert.equal(vendorMod.detectModelVendor("relay", "nai-diffusion-4"), "novelai");
    assert.equal(vendorMod.detectModelVendor("relay", "qwen3-235b"), "qwen");
    assert.equal(vendorMod.detectModelVendor("relay", "z-ai/glm-4.5"), "zhipu");
    assert.equal(vendorMod.detectModelVendor("relay", "meta-llama/llama-4-maverick"), "meta");
    assert.equal(vendorMod.detectModelVendor("relay", "mistral-large-2411"), "mistral");
    assert.equal(vendorMod.detectModelVendor("relay", "codex-mini-latest"), "openai");
    // Bare "local" must NOT match ollama; explicit ollama does
    assert.equal(vendorMod.detectModelVendor("local", "my-custom-finetune"), "generic");
    assert.equal(vendorMod.detectModelVendor("ollama", "my-custom-finetune"), "ollama");
    // formatShortModelName strips leading [relay-tag] & org/ prefixes cleanly
    assert.equal(vendorMod.formatShortModelName("[官max-code-按量计费]anthropic/claude-sonnet-4"), "claude-sonnet-4");
    assert.equal(vendorMod.formatShortModelName("[Kiro-企业正价]gemini-2.5-pro"), "gemini-2.5-pro");

    // 44b. Executable unit tests for resolveWorldbookCardBindings, resolvePresetCardBindings & classifiers
    const badgesPath = join(webRoot, "src", "UI", "Theater", "theaterAssetBadges.ts");
    const badgesTranspiled = ts
      .transpileModule(readFileSync(badgesPath, "utf8"), {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText
      .replaceAll('from "../../Service/theaterApi"', 'from "./theaterApi.mjs"')
      .replaceAll('from "./renderers/theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"');
    const outBadgesPath = join(tempDir, "theaterAssetBadges.mjs");
    writeFileSync(outBadgesPath, badgesTranspiled, "utf8");
    const badgesMod = await import(`${pathToFileURL(outBadgesPath).href}?t=${Date.now()}`);

    const sampleCards = [
      { id: "card_xuanpin", name: "玄牝学院1.01", linkedWorldbooks: ["-玄州大陆-v1.01.json"] },
      { id: "card_mingding", name: "命定之诗与黄昏之歌v4.3", linkedWorldbooks: [] },
    ];
    const dynWb = {
      id: "wb_xuanzhou",
      name: "-玄州大陆-v1.01",
      scopeTag: "卡内动态生成",
      entries: [{ name: "宗门", content: "玄州设定" }],
    };
    const wbBind = badgesMod.resolveWorldbookCardBindings(
      dynWb,
      sampleCards,
      { card_mingding: ["wb_xuanzhou"] },
      [{ id: "s1", cardId: "card_xuanpin", worldbookIds: ["wb_xuanzhou"] }],
    );
    assert.equal(wbBind.isCardBound, true);
    assert.equal(wbBind.isDynamicCardGenerated, true);
    assert.equal(wbBind.declaredCards.length, 1);
    assert.equal(wbBind.prefCards.length, 1);
    assert.equal(wbBind.sessionCount, 1);

    const wbClass = badgesMod.classifyTheaterWorldbook(dynWb, [], { cards: sampleCards });
    assert.equal(wbClass.category, "card_bound", `卡内动态生成 worldbook must classify as card_bound, got: ${wbClass.category}`);
    assert.equal(wbClass.isCardBound, true);

    const mingdingPreset = {
      id: "preset_mingding",
      name: "命定之诗 Prime-1.18",
      outputMode: "direct_narrative",
      prompts: [],
      regexScripts: [],
      tavernHelperScripts: [],
    };
    const presetBind = badgesMod.resolvePresetCardBindings(
      mingdingPreset,
      sampleCards,
      { card_mingding: "preset_mingding" },
      [{ id: "s2", cardId: "card_mingding", presetId: "preset_mingding" }],
      "preset_other",
    );
    assert.equal(presetBind.isCardBound, true);
    assert.equal(presetBind.boundCards.length, 1);
    assert.equal(presetBind.boundCards[0].id, "card_mingding");
    assert.equal(presetBind.pinnedSessionCount, 1);
    assert.equal(presetBind.isGlobalDefault, false);

    const presetClass = badgesMod.classifyTheaterPreset(mingdingPreset, {
      cards: sampleCards,
      cardPresetPrefs: { card_mingding: "preset_mingding" },
    });
    assert.notEqual(
      presetClass.effectiveScopeTag,
      "Gemini专用",
      `命定之诗 must not be misclassified as Gemini专用, got: ${presetClass.effectiveScopeTag}`,
    );
    assert.equal(presetClass.category, "card_bound");

    // 44c. Structural wiring for theater_set_card_preset_pref, snapshot pref exports & vendor icon call sites
    const theaterModRsSrc = readFileSync(join(webRoot, "..", "crates", "core", "src", "runtime", "theater", "mod.rs"), "utf8");
    const theaterDispatchRsSrc = readFileSync(join(webRoot, "..", "crates", "core", "src", "runtime", "theater", "dispatch.rs"), "utf8");
    const modelRouteSelectSrc = readFileSync(join(webRoot, "src", "UI", "Settings", "ModelRouteSelect.tsx"), "utf8");

    assert.match(busSrc, /theater_set_card_preset_pref/, "commandBus must dispatch theater_set_card_preset_pref");
    assert.match(apiSrc, /setCardPresetPref/, "theaterApi must expose setCardPresetPref");
    assert.match(apiSrc, /cardPresetPrefs\??:/, "TheaterStateSnapshot must type cardPresetPrefs");
    assert.match(apiSrc, /cardWorldbookPrefs\??:/, "TheaterStateSnapshot must type cardWorldbookPrefs");
    assert.match(theaterDispatchRsSrc, /"theater_set_card_preset_pref"/, "Rust theater dispatch must handle theater_set_card_preset_pref");
    assert.match(theaterModRsSrc, /"cardWorldbookPrefs"/, "Rust theater snapshot must export cardWorldbookPrefs");
    assert.match(theaterModRsSrc, /"cardPresetPrefs"/, "Rust theater snapshot must export cardPresetPrefs");
    assert.match(modelRouteSelectSrc, /TheaterVendorLogo/, "Settings ModelRouteSelect must render TheaterVendorLogo");
    assert.match(topBarSrc, /vendorOverride=/, "TheaterTopBar must pass vendorOverride to TheaterVendorLogo");
    assert.match(codexSrc, /vendorOverride=\{existing\?\.vendorLogo\}/, "TheaterCodexView must pass vendorOverride={existing?.vendorLogo}");
  }

  // 45. Card Gallery URL Sanitization + Resilient Loading + Frameless TavernCompat Status Panel + Empty-State QR Cleanup
  {
    // 45a. Executable unit tests for sanitizeCardImageUrl & extractImageUrlsFromText
    writeFileSync(
      join(tempDir, "tauriCore.mjs"),
      'export const convertFileSrc = (p) => `asset://${String(p)}`;\n',
      "utf8",
    );
    const scriptCgPath = join(webRoot, "src", "UI", "Theater", "scriptCgGallery.ts");
    const scriptCgTranspiled = ts.transpileModule(readFileSync(scriptCgPath, "utf8"), {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
        importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
      },
    }).outputText;
    const outScriptCgPath = join(tempDir, "scriptCgGallery.mjs");
    writeFileSync(outScriptCgPath, scriptCgTranspiled, "utf8");
    const scriptCgMod = await import(`${pathToFileURL(outScriptCgPath).href}?t=${Date.now()}`);

    const cardGalleryPath = join(webRoot, "src", "UI", "Theater", "cardGallery.ts");
    const cardGalleryTranspiled = ts
      .transpileModule(readFileSync(cardGalleryPath, "utf8"), {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText
      .replaceAll('from "@tauri-apps/api/core"', 'from "./tauriCore.mjs"')
      .replaceAll('from "./scriptCgGallery"', 'from "./scriptCgGallery.mjs"');
    const outCardGalleryPath = join(tempDir, "cardGallery.mjs");
    writeFileSync(outCardGalleryPath, cardGalleryTranspiled, "utf8");
    const cardGalleryMod = await import(`${pathToFileURL(outCardGalleryPath).href}?t=${Date.now()}`);

    const validPng = "https://files.catbox.moe/abc.png";
    const validDataUri =
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    // Must accept valid remote image URLs & valid data:image URIs
    assert.equal(scriptCgMod.sanitizeCardImageUrl(validPng), validPng);
    assert.equal(scriptCgMod.sanitizeCardImageUrl(validDataUri), validDataUri);

    // Must reject JS concat, regex capture placeholders, template literals, mustache macros, @import / font CSS URLs
    const rejectedUrls = [
      "' + defaultUrl +",
      "https://files.catbox.moe/$3.png",
      "https://files.catbox.moe/${url}.png",
      "https://files.catbox.moe/{{char}}/portrait.png",
      "@import url('https://fonts.googleapis.com/css2?family=Noto+Serif+SC')",
      "https://fonts.googleapis.com/css2?family=Noto+Serif+SC",
      "https://fonts.gstatic.com/s/inter/v18/font.woff2",
      "https://cdn.example.com/styles/theme.css",
      "https://files.catbox.moe/",
      "data:image/removed",
    ];
    for (const bad of rejectedUrls) {
      assert.equal(
        scriptCgMod.sanitizeCardImageUrl(bad),
        null,
        `sanitizeCardImageUrl must reject malformed/non-image candidate: ${bad}`,
      );
    }

    // extractImageUrlsFromText must filter out JS concat / $3 / ${url} / {{char}} / @import / font CSS while keeping real images & static const concats
    const mixedCardText = `
      <style>
        @import url('https://fonts.googleapis.com/css2?family=Noto+Serif+SC');
        @import url("https://cdn.example.com/custom-font.css");
        .icon { background-image: url('https://fonts.gstatic.com/s/font.woff2'); }
        .bg { background-image: url('${validPng}'); }
      </style>
      <script>
        const BASE_URL = 'https://files.catbox.moe';
        const html = '<img src="' + defaultUrl + '">';
        const tpl = '<img src="https://files.catbox.moe/$3.png">';
        const lit = '<img src="https://files.catbox.moe/\${url}.png">';
        const macro = '<img src="https://files.catbox.moe/{{char}}.png">';
        const resolved = BASE_URL + '/static_ok.png';
      </script>
      <img src="${validDataUri}" alt="inline pixel">
    `;
    const extracted = cardGalleryMod.extractImageUrlsFromText(mixedCardText).map((x) => x.url);
    assert.ok(extracted.includes(validPng), `extractImageUrlsFromText must accept ${validPng}, got: ${JSON.stringify(extracted)}`);
    assert.ok(extracted.includes(validDataUri), `extractImageUrlsFromText must accept valid data:image URI`);
    assert.ok(
      extracted.includes("https://files.catbox.moe/static_ok.png"),
      `extractImageUrlsFromText must resolve static BASE_URL concatenation, got: ${JSON.stringify(extracted)}`,
    );
    assert.equal(
      extracted.length,
      3,
      `extractImageUrlsFromText must reject all malformed/font/CSS entries and return exactly 3 valid URLs, got: ${JSON.stringify(extracted)}`,
    );

    // 45b. Structural wiring for useResilientGalleryImage, sandbox_protocol.rs /proxy CORP, frameless status panel & empty-state QR hiding
    const galleryModalSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterGalleryModal.tsx"),
      "utf8",
    );
    const sandboxProtocolRsSrc = readFileSync(
      join(webRoot, "..", "crates", "tauri", "src", "sandbox_protocol.rs"),
      "utf8",
    );
    const coreSandboxProtocolRsSrc = readFileSync(
      join(webRoot, "..", "crates", "core", "src", "infra", "sandbox_protocol.rs"),
      "utf8",
    );

    const mediaProxySrc45 = readFileSync(
      join(webRoot, "src", "Service", "theaterMediaProxy.ts"),
      "utf8",
    );

    assert.match(galleryModalSrc, /function\s+useResilientGalleryImage\b/, "TheaterGalleryModal must define useResilientGalleryImage");
    assert.match(galleryModalSrc, /referrerPolicy="no-referrer"/, "TheaterGalleryModal must set referrerPolicy=\"no-referrer\" on gallery images");
    assert.match(galleryModalSrc, /resolveTheaterImageUrl\(/, "TheaterGalleryModal must delegate proxy/gallery URL resolution to theaterMediaProxy.resolveTheaterImageUrl");
    assert.match(mediaProxySrc45, /\/proxy\?url=\$\{encodeURIComponent\(/, "theaterMediaProxy.ts must construct sandbox /proxy?url= endpoint");
    assert.match(galleryModalSrc, /MAX_CONCURRENT_REMOTE_LOADS/, "TheaterGalleryModal must bound concurrent remote gallery image loads");

    assert.match(
      sandboxProtocolRsSrc,
      /core_proto::handle_sandbox_http_request/,
      "tauri sandbox_protocol.rs must delegate to shared elaina_core::infra::sandbox_protocol::handle_sandbox_http_request",
    );
    assert.match(
      coreSandboxProtocolRsSrc,
      /pub\s+fn\s+desktop\s*\(\)[\s\S]*?proxy_corp_policy:\s*"cross-origin"[\s\S]*?static_asset_corp_policy:\s*"same-origin"/,
      "core sandbox_protocol.rs Desktop profile must keep proxy CORP cross-origin and static asset CORP same-origin",
    );
    assert.match(
      coreSandboxProtocolRsSrc,
      /pub\s+fn\s+build_response\b[\s\S]*?"Cross-Origin-Resource-Policy"/,
      "core sandbox_protocol.rs build_response must emit Cross-Origin-Resource-Policy",
    );
    assert.match(
      coreSandboxProtocolRsSrc,
      /pub\s+fn\s+build_file_response\b[\s\S]*?"Cross-Origin-Resource-Policy"/,
      "core sandbox_protocol.rs build_file_response must emit Cross-Origin-Resource-Policy",
    );
    assert.match(
      coreSandboxProtocolRsSrc,
      /pub\s+fn\s+build_media_or_ranged_response_with_profile\b[\s\S]*?"Cross-Origin-Resource-Policy"[\s\S]*?profile\.proxy_corp_policy/,
      "core sandbox_protocol.rs /proxy responses must emit profile.proxy_corp_policy (cross-origin)",
    );

    assert.match(tavernSrc, /data-testid="tavern-frameless-status-panel"/, "TavernCompatRenderer must render frameless status panel container");
    assert.match(tavernSrc, /data-testid="status-widget-external-bar"/, "TavernCompatRenderer must render external micro-bar above frameless status panel");
    assert.match(
      composerToolbarSrc,
      /\(quickReplyCount\s*>\s*0\s*\|\|\s*quickReplyBarOpen\)[\s\S]*?data-testid="composer-quick-reply-btn"/,
      "TheaterComposerToolbar must hide composer-quick-reply-btn when quickReplyCount === 0 && !quickReplyBarOpen",
    );
    assert.match(
      composerToolbarSrc,
      /data-testid="settings-quick-reply-toggle"/,
      "TheaterComposerToolbar must expose settings-quick-reply-toggle inside 设定 popover",
    );
  }

  // 46. Offline-Bundled Official AI Vendor SVGs (@lobehub/icons-static-svg) & External Bar Top-Padding Clip Guard
  {
    const vendorIconsDir = join(webRoot, "src", "assets", "vendor-icons");
    const vendorLogoSrc = readFileSync(join(webRoot, "src", "UI", "Theater", "TheaterVendorLogo.tsx"), "utf8");
    const colorIconEntries = [
      ["google", "gemini-color.svg"],
      ["anthropic", "claude-color.svg"],
      ["deepseek", "deepseek-color.svg"],
      ["qwen", "qwen-color.svg"],
      ["zhipu", "zhipu-color.svg"],
      ["minimax", "minimax-color.svg"],
      ["bytedance", "doubao-color.svg"],
      ["meta", "meta-color.svg"],
      ["mistral", "mistral-color.svg"],
      ["stepfun", "stepfun-color.svg"],
      ["tencent", "hunyuan-color.svg"],
      ["baidu", "wenxin-color.svg"],
      ["cohere", "cohere-color.svg"],
      ["perplexity", "perplexity-color.svg"],
      ["nvidia", "nvidia-color.svg"],
      ["microsoft", "microsoft-color.svg"],
      ["amazon", "nova-color.svg"],
      ["siliconflow", "siliconcloud-color.svg"],
    ];
    const adaptiveCurrentColorFiles = [
      "openai.svg",
      "grok.svg",
      "kimi-color.svg",
      "yi-color.svg",
      "novelai.svg",
      "ollama.svg",
      "openrouter.svg",
    ];
    assert.ok(
      existsSync(join(vendorIconsDir, "LICENSE.md")),
      "vendor-icons/LICENSE.md attribution note must exist",
    );
    const vendorIconsIndexMod = await import(
      `${pathToFileURL(join(tempDir, "vendorIconsIndex.mjs")).href}?t=${Date.now()}`
    );
    let totalVendorSvgBytes = 0;
    for (const fileName of [...colorIconEntries.map(([, f]) => f), ...adaptiveCurrentColorFiles]) {
      const fullPath = join(vendorIconsDir, fileName);
      assert.ok(existsSync(fullPath), `Bundled official vendor SVG must exist: ${fileName}`);
      const content = readFileSync(fullPath, "utf8");
      const bytes = Buffer.byteLength(content, "utf8");
      totalVendorSvgBytes += bytes;
      assert.ok(bytes >= 200 && bytes <= 8192, `Official SVG ${fileName} size out of bounds (${bytes}B)`);
      assert.ok(content.trim().startsWith("<svg") && content.includes("</svg>"), `Invalid SVG body: ${fileName}`);
      assert.ok(!/<script\b/i.test(content), `Forbidden <script> in official SVG: ${fileName}`);
      const externalUrls = (content.match(/https?:\/\/[^"'\s>]+/g) || []).filter(
        (u) => !u.startsWith("http://www.w3.org/"),
      );
      assert.deepEqual(externalUrls, [], `Official SVG ${fileName} must contain zero external network URLs`);
    }
    for (const [vendorKey, fileName] of colorIconEntries) {
      const content = readFileSync(join(vendorIconsDir, fileName), "utf8").trim();
      assert.ok(
        !content.includes("currentColor"),
        `Color <img> SVG ${fileName} must not depend on currentColor (would turn black in dark mode)`,
      );
      assert.equal(
        vendorIconsIndexMod.VENDOR_COLOR_SVG_SOURCES[vendorKey],
        content,
        `vendor-icons/index.ts entry for ${vendorKey} must match ${fileName} verbatim`,
      );
      assert.ok(
        String(vendorIconsIndexMod.COLOR_VENDOR_ICON_DATA_URLS[vendorKey] ?? "").startsWith(
          "data:image/svg+xml;charset=utf-8,",
        ),
        `COLOR_VENDOR_ICON_DATA_URLS.${vendorKey} must expose a valid UTF-8 SVG data URI`,
      );
    }
    for (const fileName of adaptiveCurrentColorFiles) {
      const content = readFileSync(join(vendorIconsDir, fileName), "utf8");
      assert.ok(
        content.includes("currentColor"),
        `Adaptive SVG ${fileName} must use currentColor for light/dark theme contrast`,
      );
    }
    assert.ok(
      totalVendorSvgBytes < 80 * 1024,
      `Total bundled vendor SVG footprint must be < 80 KB, got ${totalVendorSvgBytes}B`,
    );
    assert.match(
      vendorLogoSrc,
      /<img[\s\S]*?draggable=\{false\}[\s\S]*?object-contain/,
      "TheaterVendorLogo must render color official SVGs via <img> with draggable={false} and object-contain",
    );
    assert.ok(
      tavernSrc.includes('className="group/widget relative pt-6 mb-2 w-full font-sans tracking-normal"'),
      "TavernCompatRenderer must reserve non-collapsing pt-6 top padding above inline/status widgets so external micro-bars never clip",
    );
  }

  // 47. Fix Bundles X (Overlay Framing & Toggle UX), Y (67-Card Rendering Fixes),
  // Z (Dark-Mode Typography), and W (Radix Select + Worldbook Prose Font & Scroll Memory)
  {
    const theaterUiDir = join(webRoot, "src", "UI", "Theater");
    const walkFiles = (dir, exts) => {
      const out = [];
      for (const name of readdirSync(dir)) {
        const full = join(dir, name);
        const st = statSync(full);
        if (st.isDirectory()) out.push(...walkFiles(full, exts));
        else if (exts.some((ext) => name.endsWith(ext))) out.push(full);
      }
      return out;
    };

    // 47a. Bundle X: zero `top-[52px]` across Theater overlays/styles + Stage Body & shortcut toggle contracts
    const theaterStyleAndTsx = walkFiles(theaterUiDir, [".ts", ".tsx", ".css"]);
    const top52Hits = [];
    for (const f of theaterStyleAndTsx) {
      if (readFileSync(f, "utf8").includes("top-[52px]")) top52Hits.push(f);
    }
    assert.deepEqual(
      top52Hits,
      [],
      `Bundle X: zero top-[52px] offsets may remain under UI/Theater, found in: ${top52Hits.join(", ")}`,
    );
    const shortcutsHookSrc = readFileSync(
      join(theaterUiDir, "hooks", "useTheaterKeyboardShortcuts.ts"),
      "utf8",
    );
    assert.match(windowSrc, /data-testid="theater-stage-body"/, "TheaterWindow must mount theater-stage-body flex container");
    assert.match(topBarSrc, /z-\[60\]/, "TheaterTopBar header must stay elevated at z-[60] above Stage Body overlays");
    assert.match(topBarSrc, /modelMenuRef[\s\S]*?viewMenuRef/, "TheaterTopBar must track modelMenuRef & viewMenuRef for click-outside dismissal");
    assert.match(shortcutsHookSrc, /p\.syncOpen/, "useTheaterKeyboardShortcuts must include syncOpen in modalBlocking & Esc handling");
    assert.match(shortcutsHookSrc, /setSearchOpen\(\(v\)\s*=>\s*!v\)/, "Ctrl+F must toggle searchOpen open/closed");
    assert.match(shortcutsHookSrc, /quickReplyBarOpen[\s\S]*?dockOverlayOpen/, "Esc must dismiss quickReplyBarOpen & dockOverlayOpen");

    // 47b. Bundle Y: cardAccentExtractor dark-card classification, expandLegacyAngleMacros, themeTokens, host/bridge guards
    const themeTokensTranspiled = ts.transpileModule(
      readFileSync(join(webRoot, "src", "Sandbox", "themeTokens.ts"), "utf8"),
      { compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 } },
    ).outputText;
    writeFileSync(join(tempDir, "themeTokens_b47.mjs"), themeTokensTranspiled, "utf8");
    const themeTokensMod = await import(`${pathToFileURL(join(tempDir, "themeTokens_b47.mjs")).href}?t=${Date.now()}`);

    for (const surface of ["parchment", "nocturne", "vellum", "adaptive"]) {
      const tokens = themeTokensMod.resolveSmartThemeTokens(surface).vars;
      assert.equal(tokens["--mainFontSize"], "15px", `themeTokens(${surface}) must define --mainFontSize: 15px`);
      assert.ok(tokens["--black70a"] && tokens["--white70a"] && tokens["--grey70"], `themeTokens(${surface}) must define ST alpha/grey vars`);
    }

    const accentTranspiled = ts
      .transpileModule(readFileSync(join(theaterUiDir, "cardAccentExtractor.ts"), "utf8"), {
        compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
      })
      .outputText.replaceAll('from "../../Sandbox/themeTokens"', 'from "./themeTokens_b47.mjs"');
    writeFileSync(join(tempDir, "cardAccentExtractor_b47.mjs"), accentTranspiled, "utf8");
    const accentMod = await import(`${pathToFileURL(join(tempDir, "cardAccentExtractor_b47.mjs")).href}?t=${Date.now()}`);

    const darkSchemeCard = accentMod.extractAccentFromHtmlSync({
      cardId: "b47_dark_scheme",
      htmlSamples: [
        `<style>:root { color-scheme: dark; --accent: #cdb27c; } body { color: #f2ece2; } .chip { background: #f5f5f5; color: #111; }</style><div class="chip">Badge</div>`,
      ],
    });
    assert.equal(
      darkSchemeCard?.isDarkCard,
      true,
      `cardAccentExtractor must classify color-scheme: dark cards as isDarkCard: true, got: ${JSON.stringify(darkSchemeCard)}`,
    );
    const lightParchmentCard = accentMod.extractAccentFromHtmlSync({
      cardId: "b47_light_parchment",
      htmlSamples: [
        `<style>body { background: #faf5ea; color: #2b211a; } .accent { color: #8b3a3a; }</style><div class="accent">正文</div>`,
      ],
    });
    assert.equal(
      lightParchmentCard?.isDarkCard,
      false,
      `Light parchment card must stay isDarkCard: false, got: ${JSON.stringify(lightParchmentCard)}`,
    );

    assert.equal(
      rich.expandLegacyAngleMacros(
        "你好 {{user}} 与 {{User}} 以及 <user>，我是 {{char}} / {{CHAR}} / <char>。",
        "旅人",
        "伊蕾娜",
      ),
      "你好 旅人 与 旅人 以及 旅人，我是 伊蕾娜 / 伊蕾娜 / 伊蕾娜。",
      "expandLegacyAngleMacros must expand {{user}}/{{char}} case-insensitively alongside <user>/<char>",
    );

    const sandboxHostHtmlSrc47 = readFileSync(join(webRoot, "sandbox", "host.html"), "utf8");
    const proxyRouterSrc47 = readFileSync(join(webRoot, "src", "Sandbox", "proxyRouter.ts"), "utf8");
    assert.match(
      sandboxHostHtmlSrc47,
      /#elaina-sandbox-root\s*\{[\s\S]*?display:\s*flow-root;/,
      "sandbox/host.html must set #elaina-sandbox-root { display: flow-root } to prevent margin-collapse clipping",
    );
    assert.match(sandboxHostSrc, /syncSandboxRootHorizontalOverflow[\s\S]*?"clip"\s*:\s*"auto"/, "Sandbox host.ts must use overflow-x: clip for off-canvas drawers");
    assert.match(sandboxHostSrc, /w\.tailwind\s*=\s*\{\s*config:\s*\{\}\s*\}/, "Sandbox host.ts must guard window.tailwind on failed Tailwind CDN loads");
    assert.match(bridgeSrc, /duringGenerating/, "tavernBridge.ts must expose window.builtin.duringGenerating()");
    assert.match(proxyRouterSrc47, /isFontAwesomeStylesheetUrl/, "proxyRouter.ts must export isFontAwesomeStylesheetUrl");

    // 47c. Bundle Z: resolveEffectiveTavernTypography dark-mode preservation + Codex preview contrast wiring
    const typographyTranspiled = ts
      .transpileModule(readFileSync(join(theaterUiDir, "theaterTypography.ts"), "utf8"), {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText.replaceAll('from "./cardAccentExtractor"', 'from "./cardAccentExtractor_b47.mjs"');
    writeFileSync(join(tempDir, "theaterTypography_b47.mjs"), typographyTranspiled, "utf8");
    const typoMod = await import(`${pathToFileURL(join(tempDir, "theaterTypography_b47.mjs")).href}?t=${Date.now()}`);

    const customTypo = typoMod.createDefaultTypographyConfig();
    customTypo.presetId = "custom_test";
    customTypo.roles.narration = {
      ...customTypo.roles.narration,
      color: "#2E5641",
      bold: true,
      italic: true,
      subtleBg: true,
      fontScale: 0.95,
    };
    customTypo.roles.dialogue = {
      ...customTypo.roles.dialogue,
      color: "#2C4170",
      bold: false,
      italic: false,
      subtleBg: true,
      fontScale: 1.05,
    };
    const darkResolved = typoMod.resolveEffectiveTavernTypography({
      typography: customTypo,
      stageTheme: "adaptive",
      cardAccent: {
        accentHex: "#ff44aa",
        accentInkHex: "#ff88cc",
        tintRgba: "rgba(255,68,170,0.1)",
        borderRgba: "rgba(255,68,170,0.25)",
        isDarkCard: true,
      },
    });
    assert.equal(darkResolved.roles.narration.bold, true, "Dark resolve must preserve custom narration bold");
    assert.equal(darkResolved.roles.narration.italic, true, "Dark resolve must preserve custom narration italic");
    assert.equal(darkResolved.roles.narration.subtleBg, true, "Dark resolve must preserve custom narration subtleBg");
    assert.equal(darkResolved.roles.narration.fontScale, 0.95, "Dark resolve must preserve custom narration fontScale");
    assert.equal(darkResolved.roles.dialogue.bold, false, "Dark resolve must preserve custom dialogue bold: false");
    assert.equal(darkResolved.roles.dialogue.subtleBg, true, "Dark resolve must preserve custom dialogue subtleBg: true");
    assert.notEqual(
      darkResolved.roles.dialogue.color.toLowerCase(),
      "#ff44aa",
      "Generic card accent must NOT overwrite user-selected dialogue hue in adaptive dark mode",
    );
    const parseHex = (h) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
    const [nr, ng, nb] = parseHex(darkResolved.roles.narration.color);
    assert.ok(
      ng > nr && ng > nb && (Math.max(nr, ng, nb) + Math.min(nr, ng, nb)) / 510 >= 0.72,
      `Adapted dark narration green #2E5641 must preserve green hue at high lightness, got ${darkResolved.roles.narration.color}`,
    );
    const neutralDark = typoMod.resolveEffectiveTavernTypography({
      typography: typoMod.applyPalettePreset(typoMod.createDefaultTypographyConfig(), "classic_ink"),
      stageTheme: "nocturne",
    });
    assert.equal(neutralDark.roles.narration.color, "#E6E2DC", "Near-neutral narration ink must adapt to warm ivory #E6E2DC on nocturne");
    assert.equal(neutralDark.roles.dialogue.color, "#F4E4C8", "Near-neutral dialogue ink must adapt to warm champagne #F4E4C8 on nocturne");
    assert.match(codexSrc, /data-testid="typography-preview-box"/, "TheaterCodexView must expose typography-preview-box");
    assert.match(codexSrc, /data-testid="typography-preview-toggle-dark"/, "TheaterCodexView must expose dark preview toggle");
    assert.match(codexSrc, /data-testid="typography-preview-toggle-parchment"/, "TheaterCodexView must expose parchment preview toggle");

    // 47d. Bundle W: zero raw `<select\b` under UI/Theater, Radix Select tone="auto" dark portal,
    // Worldbook prose font-sans default + 正文/等宽 toggle + wbScrollMapRef per-entry scroll memory
    const theaterTsFiles = walkFiles(theaterUiDir, [".ts", ".tsx"]);
    const rawSelectHits = [];
    for (const f of theaterTsFiles) {
      if (/<select\b/.test(readFileSync(f, "utf8"))) rawSelectHits.push(f);
    }
    assert.deepEqual(
      rawSelectHits,
      [],
      `Bundle W: zero raw HTML <select> elements may remain under UI/Theater, found in: ${rawSelectHits.join(", ")}`,
    );
    const selectUiSrc = readFileSync(join(webRoot, "src", "UI", "ui", "select.tsx"), "utf8");
    assert.match(selectUiSrc, /tone\s*=\s*"parchment"/, "Select must default tone to 'parchment' (preserving Settings)");
    assert.match(selectUiSrc, /size\s*=\s*"md"/, "Select must default size to 'md' (preserving Settings)");
    assert.match(selectUiSrc, /tone\s*===\s*"auto"/, "Select must support tone='auto' dark detection");
    assert.match(selectUiSrc, /z-\[115\]/, "Select Portal Content must render at z-[115] above Theater overlays");
    assert.match(selectUiSrc, /data-elaina-select-content="1"/, "Select Portal Content must tag data-elaina-select-content='1'");
    assert.match(codexSrc, /useState\(false\).*|\bproseMonoMode,\s*setProseMonoMode\]\s*=\s*useState\(false\)/, "Codex proseMonoMode must default to false (font-sans)");
    assert.match(codexSrc, /font-sans !text-\[13\.5px\] !leading-\[1\.8\]/, "Codex Worldbook/Preset prose textarea must default to eye-comfort font-sans");
    assert.match(codexSrc, /wbScrollMapRef\s*=\s*useRef<Map<string,\s*number>>/, "Codex must persist per-entry Worldbook scrollTop in wbScrollMapRef");
    assert.match(codexSrc, /presetBlockScrollMapRef\s*=\s*useRef<Map<string,\s*number>>/, "Codex must persist per-block Preset scrollTop in presetBlockScrollMapRef");
  }

  // 48. Bundle V Invariants (Persistent Media Disk Cache, Thinking Leak Recovery & Dedup,
  // Fixed-Modal Auto-Expand, Content Inset Alignment & Session Script Hydration)
  {
    // 48a. Rust low-memory sleep RAM-only purge & Android /proxy CORP: cross-origin
    const tauriLibRsSrc = readFileSync(join(webRoot, "..", "crates", "tauri", "src", "lib.rs"), "utf8");
    const androidSandboxRsSrc = readFileSync(
      join(webRoot, "..", "crates", "theater-android", "src", "sandbox_protocol.rs"),
      "utf8",
    );
    const coreSandboxRsSrc48 = readFileSync(
      join(webRoot, "..", "crates", "core", "src", "infra", "sandbox_protocol.rs"),
      "utf8",
    );
    assert.match(
      tauriLibRsSrc,
      /SandboxProxyCache>\(\)\s*\.purge_memory\(\)/,
      "lib.rs low-memory sleep must call SandboxProxyCache::purge_memory() to preserve disk cache",
    );
    assert.ok(
      !/SandboxProxyCache>\(\)\s*\.purge\(\)/.test(tauriLibRsSrc),
      "lib.rs must NOT call legacy .purge() on SandboxProxyCache during low-memory sleep",
    );
    assert.match(
      androidSandboxRsSrc,
      /SandboxPlatformProfile::android\(\)[\s\S]*?core_proto::handle_sandbox_http_request/,
      "theater-android/src/sandbox_protocol.rs must delegate to shared core sandbox_protocol with SandboxPlatformProfile::android()",
    );
    assert.match(
      coreSandboxRsSrc48,
      /pub\s+fn\s+android\s*\(\)[\s\S]*?proxy_corp_policy:\s*"cross-origin"/,
      "core sandbox_protocol.rs Android profile must enforce Cross-Origin-Resource-Policy: cross-origin for /proxy responses",
    );

    // 48b. Unified theaterMediaProxy.ts routing & zero `_r=` pollution inside `url=`
    const mediaProxyPath = join(webRoot, "src", "Service", "theaterMediaProxy.ts");
    const mediaProxySrc = readFileSync(mediaProxyPath, "utf8");
    const galleryModalSrc48 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterGalleryModal.tsx"),
      "utf8",
    );
    const shadowWidgetSrc48 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "renderers", "TheaterLightShadowWidget.tsx"),
      "utf8",
    );
    assert.match(mediaProxySrc, /export\s+function\s+resolveTheaterImageUrl\b/, "theaterMediaProxy.ts must export resolveTheaterImageUrl");
    assert.match(mediaProxySrc, /\/proxy\?url=\$\{encodeURIComponent\(/, "theaterMediaProxy.ts must construct /proxy?url=${encodeURIComponent(...)");
    assert.match(galleryModalSrc48, /import[\s\S]*?\bresolveTheaterImageUrl\b[\s\S]*?from\s+["']\.\.\/\.\.\/\.\.\/Service\/theaterMediaProxy["']/, "TheaterGalleryModal.tsx must import resolveTheaterImageUrl");
    assert.match(styledRunSrc, /import[\s\S]*?\bresolveTheaterImageUrl\b[\s\S]*?from\s+["']\.\.\/\.\.\/Service\/theaterMediaProxy["']/, "TheaterStyledRun.tsx must import resolveTheaterImageUrl");
    assert.match(shadowWidgetSrc48, /import[\s\S]*?\bresolveTheaterImageUrl\b[\s\S]*?from\s+["']\.\.\/\.\.\/\.\.\/Service\/theaterMediaProxy["']/, "TheaterLightShadowWidget.tsx must import resolveTheaterImageUrl");

    writeFileSync(
      join(tempDir, "theaterBridgeHost_b48.mjs"),
      'export function resolveSandboxOrigin() { return { origin: "http://elaina-sandbox.localhost", proxyAvailable: true, isIsolatedOrigin: true, status: "ok" }; }\n',
      "utf8",
    );
    writeFileSync(
      join(tempDir, "cardGallery_b48.mjs"),
      'export function resolveLocalGalleryOverride(u) { return u === "cg_smile.png" ? "/mock-gallery/cg_smile.png" : null; }\n',
      "utf8",
    );
    const mediaProxyTranspiled = ts
      .transpileModule(mediaProxySrc, {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
          importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
        },
      })
      .outputText
      .replaceAll('from "./theaterBridgeHost"', 'from "./theaterBridgeHost_b48.mjs"')
      .replaceAll('from "../UI/Theater/cardGallery"', 'from "./cardGallery_b48.mjs"');
    const outMediaProxyPath = join(tempDir, "theaterMediaProxy_b48.mjs");
    writeFileSync(outMediaProxyPath, mediaProxyTranspiled, "utf8");
    const mediaProxyMod = await import(`${pathToFileURL(outMediaProxyPath).href}?t=${Date.now()}`);

    const proxiedRetry = mediaProxyMod.resolveTheaterImageUrl(
      "https://cdn.example.com/cg/scene.png?ex=abc&_r=999&hm=xyz",
      { bypassCache: true, retryNonce: 4242, cardId: "card_test" },
    );
    const parsedProxy = new URL(proxiedRetry);
    assert.equal(parsedProxy.pathname, "/proxy");
    assert.equal(
      parsedProxy.searchParams.get("url"),
      "https://cdn.example.com/cg/scene.png?ex=abc&hm=xyz",
      "resolveTheaterImageUrl must strip internal _r= and NEVER embed _r= inside the url= query param",
    );
    assert.equal(parsedProxy.searchParams.get("bypass_cache"), "1");
    assert.equal(parsedProxy.searchParams.get("_r"), "4242");
    assert.equal(parsedProxy.searchParams.get("card"), "card_test");
    assert.equal(
      mediaProxyMod.resolveTheaterImageUrl("cg_smile.png"),
      "/mock-gallery/cg_smile.png",
      "resolveTheaterImageUrl must resolve bare local gallery filenames via resolveLocalGalleryOverride",
    );

    // 48c. TavernCompatRenderer bounds inset, narrowed widgetDiagCounts & merged sessionInjectedStyles
    assert.match(tavernSrc, /onContentBoundsChange=\{\(\{\s*contentInsetRight\s*\}\)/, "TavernCompatRenderer must wire onContentBoundsChange");
    assert.match(tavernSrc, /statusContentInsetRight/, "TavernCompatRenderer must align status external bar with statusContentInsetRight");
    assert.match(
      tavernSrc,
      /const\s+count\s*=\s*diag\.scriptErrors\.length\s*\+\s*\(diag\.tauriLeakDetected\s*\?\s*1\s*:\s*0\);/,
      "TavernCompatRenderer must restrict widgetDiagCounts to scriptErrors + tauriLeakDetected",
    );
    assert.ok(
      !/diag\.missingApis\.length|diag\.failedUrls\.length/.test(tavernSrc),
      "TavernCompatRenderer must NOT count benign missingApis or failedUrls toward widgetDiagCounts",
    );
    assert.match(
      tavernSrc,
      /effectiveSharedStyles[\s\S]*?sessionInjectedStyles/,
      "TavernCompatRenderer must merge sessionInjectedStyles into effectiveSharedStyles",
    );

    // 48d. Identical statusWidgets deduplication in theaterDisplayRegex.ts & theaterTurnPipeline.ts
    const displayRegexSrc48 = readFileSync(theaterDisplayRegexPath, "utf8");
    const turnPipelineSrc48 = readFileSync(theaterTurnPipelinePath, "utf8");
    assert.match(displayRegexSrc48, /export\s+function\s+dedupeStatusWidgets\b/, "theaterDisplayRegex.ts must export dedupeStatusWidgets");
    assert.match(displayRegexSrc48, /statusWidgets:\s*dedupeStatusWidgets\(/, "theaterDisplayRegex.ts must deduplicate statusWidgets");
    assert.match(turnPipelineSrc48, /dedupeStatusWidgets\(/, "theaterTurnPipeline.ts must deduplicate effectiveStatusWidgets");

    const displayRegexMod48 = await import(`${pathToFileURL(join(tempDir, "theaterDisplayRegex.mjs")).href}?t=${Date.now()}`);
    const dupWidgets = [
      { id: "st_1", html: '<div class="st">  <span>HP 90</span> </div>', title: "状态栏" },
      { id: "st_2", html: '<div class="st"><span>HP 90</span></div>', title: "状态栏" },
      { id: "st_3", html: '<div class="st"><span>MP 60</span></div>', title: "魔力栏" },
    ];
    const deduped = displayRegexMod48.dedupeStatusWidgets(dupWidgets);
    assert.equal(deduped.length, 2, `dedupeStatusWidgets must collapse identical HTML status widgets, got ${deduped.length}`);
  }

  // 49. Bundle G Invariants (Generalized Compatibility: Zero Whitelist Hydration, Host-Mount Router,
  // Zod v4 .loose(), Bridge Parity, and Rust EJS activewi + YAML)
  {
    const zodShimSrc49 = readFileSync(join(webRoot, "src", "Sandbox", "zodShim.ts"), "utf8");
    const ejsTemplateRsSrc49 = readFileSync(
      join(webRoot, "..", "crates", "core", "src", "service", "performance", "ejs_template.rs"),
      "utf8",
    );

    assert.ok(
      !/HYDRATION_MARKER_RE/.test(tavernSrc),
      "TavernCompatRenderer.tsx must no longer contain hardcoded HYDRATION_MARKER_RE whitelist",
    );
    assert.match(
      tavernSrc,
      /from\s+["']\.\/hostMountRouter["']/,
      "TavernCompatRenderer.tsx must import hostMountRouter",
    );
    assert.match(
      tavernSrc,
      /\bSandboxSessionHydrationCapability\b/,
      "TavernCompatRenderer.tsx must import SandboxSessionHydrationCapability",
    );

    assert.match(
      zodShimSrc49,
      /\bloose\s*\(\s*\)\s*\{/,
      "zodShim.ts must implement .loose() for Zod v4 object schemas",
    );
    assert.match(
      bridgeSrc,
      /USER_MESSAGE_RENDERED\s*:\s*["']user_message_rendered["']/,
      "tavernBridge.ts must expose USER_MESSAGE_RENDERED",
    );
    assert.match(
      bridgeSrc,
      /\bsetMvuData\s*:/,
      "tavernBridge.ts must expose Mvu.setMvuData",
    );
    assert.match(
      bridgeSrc,
      /\bgetVariables\s*[,:]/,
      "tavernBridge.ts must expose getVariables",
    );
    assert.match(
      bridgeSrc,
      /\bsetExtensionPrompt\b/,
      "tavernBridge.ts must expose setExtensionPrompt",
    );
    assert.match(
      bridgeSrc,
      /rawTavernHelper\.Mvu\s*=\s*mvuProxy/,
      "tavernBridge.ts must expose TavernHelper.Mvu",
    );
    assert.match(
      bridgeSrc,
      /const\s+rawSillyTavern\s*:\s*Record<string,\s*unknown>\s*=\s*\{[\s\S]*?\bTavernHelper\s*:\s*tavernHelperProxy/,
      "tavernBridge.ts must expose SillyTavern.TavernHelper",
    );

    assert.match(
      ejsTemplateRsSrc49,
      /function\s+activewi\s*\(/,
      "ejs_template.rs must implement activewi(...)",
    );
    assert.match(
      ejsTemplateRsSrc49,
      /const\s+YAML\s*=[\s\S]*?__elainaYamlStringify/,
      "ejs_template.rs must implement YAML global backed by __elainaYamlStringify",
    );
  }

  // 50. Bundle U Invariants (System-Wide Theater Typography, Icons, Control Hierarchy,
  // Catalog Redesign & Codex Worldbook Whole-Card Click Fix)
  {
    const indexCssSrc50 = readFileSync(join(webRoot, "src", "index.css"), "utf8");
    const fontSansMatch50 = indexCssSrc50.match(/--font-sans\s*:\s*([^;]+);/);
    assert.ok(fontSansMatch50, "index.css must define --font-sans");
    const fontSansVal50 = fontSansMatch50[1];
    assert.ok(
      fontSansVal50.includes("HarmonyOS Sans SC") && fontSansVal50.includes("Noto Sans SC"),
      `index.css --font-sans must include HarmonyOS Sans SC and Noto Sans SC, got: ${fontSansVal50}`,
    );
    assert.ok(
      !fontSansVal50.includes("LXGW WenKai"),
      `index.css --font-sans must NOT include LXGW WenKai, got: ${fontSansVal50}`,
    );

    const theaterIconsPath50 = join(webRoot, "src", "UI", "Theater", "TheaterIcons.tsx");
    assert.ok(existsSync(theaterIconsPath50), "TheaterIcons.tsx must exist");
    const theaterIconsSrc50 = readFileSync(theaterIconsPath50, "utf8");
    assert.match(theaterIconsSrc50, /export\s+const\s+BookmarkIcon\b/, "TheaterIcons.tsx must export BookmarkIcon");
    assert.match(
      theaterIconsSrc50,
      /export\s+const\s+MoreHorizontalIcon\b/,
      "TheaterIcons.tsx must export MoreHorizontalIcon",
    );
    assert.match(theaterIconsSrc50, /export\s+const\s+SearchIcon\b/, "TheaterIcons.tsx must export SearchIcon");

    const catalogDrawerSrc50 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterCatalogDrawer.tsx"),
      "utf8",
    );
    assert.ok(
      !catalogDrawerSrc50.includes("返回此篇 →"),
      "TheaterCatalogDrawer.tsx must contain zero '返回此篇 →' text links",
    );
    assert.ok(
      !catalogDrawerSrc50.includes("继续阅读 →"),
      "TheaterCatalogDrawer.tsx must contain zero '继续阅读 →' text links",
    );
    assert.match(
      catalogDrawerSrc50,
      /theater-bookmark-badge/,
      "TheaterCatalogDrawer.tsx must use .theater-bookmark-badge",
    );
    assert.match(
      catalogDrawerSrc50,
      /theater-session-card/,
      "TheaterCatalogDrawer.tsx must use .theater-session-card",
    );
    assert.match(
      catalogDrawerSrc50,
      /theater-catalog-menu/,
      "TheaterCatalogDrawer.tsx must use .theater-catalog-menu",
    );
    assert.ok(
      catalogDrawerSrc50.includes("世界书 {lorebookCount}"),
      "TheaterCatalogDrawer.tsx must preserve '世界书 {lorebookCount}' summary text",
    );
    assert.match(
      catalogDrawerSrc50,
      /e\.stopPropagation\(\);\s*void\s+onDeleteSession\(s\.id\);/,
      "TheaterCatalogDrawer.tsx must preserve e.stopPropagation(); void onDeleteSession(s.id) in delete confirm",
    );

    assert.match(
      codexSrc,
      /role="button"\s+tabIndex=\{0\}\s+onClick=\{\(\)\s*=>\s*setSelectedWbKey\(wb\.id\)\}/,
      "TheaterCodexView.tsx standalone Worldbook sidebar cards must wire whole-card onClick on outer container",
    );
    assert.match(
      codexSrc,
      /<label\s+onClick=\{\(e\)\s*=>\s*e\.stopPropagation\(\)\}[\s\S]*?onClick=\{\(e\)\s*=>\s*e\.stopPropagation\(\)\}\s+onChange=\{\(\)\s*=>\s*void\s+handleToggleSessionWorldbook\(wb\.id\)\}/,
      "TheaterCodexView.tsx Worldbook sidebar toggle controls must call e.stopPropagation()",
    );

    assert.match(
      folioCssSrc,
      /\.theater-stage-root\[data-stage-theme="nocturne"\]\s+\.grimoire-lace-btn--subtle\s*\{/,
      "TheaterFolio.css must define .grimoire-lace-btn--subtle dark contrast override",
    );
    assert.match(
      folioCssSrc,
      /\.theater-bookmark-badge\b/,
      "TheaterFolio.css must define .theater-bookmark-badge",
    );
    assert.match(
      folioCssSrc,
      /\.theater-session-card\s*\{/,
      "TheaterFolio.css must define .theater-session-card",
    );
  }

  // 51. Bundle C: Light-HTML inline Markdown & plain-prose blockquote rendering + Consciousness Engine & Preset/Memory naming
  {
    const displayRegexMod51 = await import(
      `${pathToFileURL(join(tempDir, "theaterDisplayRegex.mjs")).href}?t=${Date.now()}`
    );
    const sampleStyledHtmlPara =
      '抬头瞻仰<span style="color: var(--SmartThemeQuoteColor, #e18a24);">“未来左拥右抱之路”</span>的时候，师姐**顾辞**露出大红字——**「四爱专修系新生报到处」**。';
    const normalizedStyledHtml = displayRegexMod51.normalizeStaticLightHtmlFragment(sampleStyledHtmlPara);
    assert.ok(
      !normalizedStyledHtml.includes("**"),
      `normalizeStaticLightHtmlFragment must convert **bold** inside styled inline-HTML paragraphs, got: ${normalizedStyledHtml}`,
    );
    assert.match(
      normalizedStyledHtml,
      /<strong>顾辞<\/strong>[\s\S]*<strong>「四爱专修系新生报到处」<\/strong>/,
      `normalizeStaticLightHtmlFragment must wrap both bold spans in <strong>, got: ${normalizedStyledHtml}`,
    );

    const sampleQuoteProse =
      "> **【艾草变强系统已绑定！】**\n> **检测到宿主误入邪门宗门，防线：`85/100`**";
    const quoteRuns = rich.parseTheaterInlineRuns(sampleQuoteProse);
    assert.ok(
      quoteRuns.length > 0 && quoteRuns.every((r) => r.isBlockquoteLine === true),
      `Plain-prose > lines must set isBlockquoteLine=true, got: ${JSON.stringify(quoteRuns)}`,
    );
    assert.ok(
      quoteRuns.every((r) => !r.text.includes(">") && !r.text.includes("**") && !r.isHeadingLine),
      `Plain-prose > **【...】** lines must strip '>' and '**' without setting isHeadingLine, got: ${JSON.stringify(quoteRuns)}`,
    );

    const composerToolbarSrc51 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterComposerToolbar.tsx"),
      "utf8",
    );
    const presetTuningSrc51 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterPresetTuningDrawer.tsx"),
      "utf8",
    );
    const domainPersonaSrc51 = readFileSync(
      join(webRoot, "..", "crates", "core", "src", "domain", "stage", "persona_analyzer.rs"),
      "utf8",
    );
    assert.match(topBarSrc, /aria-label="预设"/, "TheaterTopBar must rename 调优台 to 预设");
    assert.match(topBarSrc, /<span>意识<\/span>/, "TheaterTopBar must expose standalone 意识 button");
    assert.match(topBarSrc, /<span>记忆<\/span>/, "TheaterTopBar must rename 备忘 to 记忆");
    assert.match(
      composerToolbarSrc51,
      /data-testid="composer-consciousness-toggle"/,
      "TheaterComposerToolbar must expose quick 意识引擎 switch in 设定 popover",
    );
    assert.match(
      presetTuningSrc51,
      /当前预设/,
      "TheaterPresetTuningDrawer must title drawer 当前预设",
    );
    assert.match(
      domainPersonaSrc51,
      /pub fn living_mind_lite_persona_analyzer_config[\s\S]*pub fn living_mind_deep_persona_analyzer_config[\s\S]*pub fn resolve_effective_discipline_note/,
      "Rust domain persona_analyzer.rs must export living_mind_lite, living_mind_deep, and resolve_effective_discipline_note",
    );
  }

  // 52. Bundle R Invariants (8-Position Worldbook UI + Floor-Aware Hydration Cache Key + Cross-Preset Unified Meta Rail)
  {
    const theaterApiSrc52 = readTheaterApiBundleSrc();
    const posTypeMatch52 = theaterApiSrc52.match(/export\s+type\s+TheaterLorebookPosition\s*=([\s\S]*?);/);
    assert.ok(posTypeMatch52, "theaterApi.ts must define TheaterLorebookPosition");
    for (const pos of [
      "before_char",
      "after_char",
      "an_top",
      "an_bottom",
      "at_depth",
      "em_top",
      "em_bottom",
      "outlet",
    ]) {
      assert.ok(
        posTypeMatch52[1].includes(`"${pos}"`),
        `TheaterLorebookPosition must include "${pos}"`,
      );
    }
    assert.match(theaterApiSrc52, /\boutletName\?\s*:\s*string\s*\|\s*null/, "TheaterLorebookEntry must define outletName");
    assert.match(
      theaterApiSrc52,
      /\bdelayUntilRecursion\?\s*:\s*number\s*\|\s*null/,
      "TheaterLorebookEntry must define delayUntilRecursion",
    );

    const cardWorkshopSrc52 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterCardWorkshop.tsx"),
      "utf8",
    );
    assert.match(
      codexSrc,
      /THEATER_LOREBOOK_POSITION_OPTIONS/,
      "TheaterCodexView.tsx must wire THEATER_LOREBOOK_POSITION_OPTIONS",
    );
    assert.match(
      codexSrc,
      /aria-label="Outlet 出口名称"/,
      "TheaterCodexView.tsx must wire Outlet 出口名称 input",
    );
    assert.match(
      cardWorkshopSrc52,
      /THEATER_LOREBOOK_POSITION_OPTIONS/,
      "TheaterCardWorkshop.tsx must wire THEATER_LOREBOOK_POSITION_OPTIONS",
    );
    assert.match(
      cardWorkshopSrc52,
      /aria-label="Outlet 出口名称"/,
      "TheaterCardWorkshop.tsx must wire Outlet 出口名称 input",
    );

    const tavernRendererSrc52 = readFileSync(tavernCompatRendererPath, "utf8");
    const grimoireRendererSrc52 = readFileSync(grimoireRendererPath, "utf8");
    assert.match(
      tavernRendererSrc52,
      /const\s+hydrationFloorScope\s*=\s*useMemo\([\s\S]*?activeNodeStatData[\s\S]*?fastFragmentHash[\s\S]*?\$\{turnId\}:\$\{widgetSeedContext\.currentMessageId/,
      "TavernCompatRenderer must compute hydrationFloorScope from turnId, currentMessageId, and activeNodeStatData hash",
    );
    assert.match(
      tavernRendererSrc52,
      /\$\{hydrationSessionKey\}:\$\{hydrationFloorScope\}:\$\{sessionHydrationRevision\}:\$\{fragHash\}/,
      "TavernCompatRenderer hydratedFragmentsCacheRef cache keys must include hydrationFloorScope",
    );
    assert.doesNotMatch(
      tavernRendererSrc52,
      /<TheaterPresetMetaRail\b/,
      "TavernCompatRenderer must keep prose 100% pure (Preset Meta moved to TheaterChapterBar popover in Bundle S)",
    );
    assert.doesNotMatch(
      grimoireRendererSrc52,
      /<TheaterPresetMetaRail\b/,
      "GrimoirePageRenderer must keep prose 100% pure (Preset Meta moved to TheaterChapterBar popover in Bundle S)",
    );

    // Executable verification of Cross-Preset Unified Meta Rail extraction & card-authored <details> guard
    const turnPipeMod52 = await import(
      `${pathToFileURL(join(tempDir, "theaterTurnPipeline.mjs")).href}?t=${Date.now()}`
    );
    const bundleRSampleRaw = [
      "暮色漫过钟楼石阶，她回望了一眼微弱的街灯。",
      "",
      "<summary>傍晚六时在钟楼前会合，获得旧档案钥匙。</summary>",
      "<comment>下一幕将进入地下阅览室触发伏笔。</comment>",
      "<details><summary>摘要</summary><p>命定预设摘要：雨夜交易达成。</p></details>",
      "<details><summary>Previous events</summary><p>Ny-Gemini recap: Met the informant at the harbor.</p></details>",
      '<details class="transam-fold" data-ta-view="brief"><summary><span>BRIEF</span><span>创作简报</span></summary><div>聚焦心理张力与伏笔回收。</div></details>',
      '<details class="card-status-box" style="border:1px solid #888"><summary>摘要</summary><p>这是角色卡自带的样式折叠卡片，绝不可被劫持。</p></details>',
    ].join("\n");

    for (const pipeline of ["tavern_compat", "grimoire"]) {
      const canonical = turnPipeMod52.buildCanonicalTheaterTurn({
        pipeline,
        rawSource: bundleRSampleRaw,
        scripts: [],
        statData: null,
        isStreaming: false,
      });
      const notes = canonical.presetMetaNotes ?? [];
      assert.ok(
        notes.some((n) => n.label === "本幕小结" && n.content.includes("旧档案钥匙")),
        `${pipeline}: <summary> must extract into presetMetaNotes (本幕小结)`,
      );
      assert.ok(
        notes.some((n) => n.label === "作者附注" && n.content.includes("地下阅览室")),
        `${pipeline}: <comment> must extract into presetMetaNotes (作者附注)`,
      );
      assert.ok(
        notes.some((n) => n.label.includes("摘要") && n.content.includes("雨夜交易达成")),
        `${pipeline}: 命定 <details><summary>摘要</summary> must extract into presetMetaNotes`,
      );
      assert.ok(
        notes.some((n) => /Previous events/i.test(n.label) && n.content.includes("harbor")),
        `${pipeline}: Ny-Gemini Previous events must extract into presetMetaNotes`,
      );
      assert.ok(
        notes.some((n) => n.kind === "brief" && n.content.includes("心理张力")),
        `${pipeline}: TRANS-AM transam-fold must extract into presetMetaNotes`,
      );
      assert.ok(
        !notes.some((n) => n.content.includes("角色卡自带的样式折叠卡片")),
        `${pipeline}: card-authored styled <details class="card-status-box"> must NOT be hijacked into presetMetaNotes`,
      );
      if (pipeline === "tavern_compat") {
        const page = canonical.tavernCompatPage;
        const cardDetailsIntact =
          (page?.prose ?? "").includes("card-status-box") ||
          (page?.inlineWidgets ?? []).some((w) => w.html.includes("card-status-box"));
        assert.ok(
          cardDetailsIntact,
          "tavern_compat: card-authored styled <details class=\"card-status-box\"> must stay intact in prose/inlineWidgets",
        );
      } else {
        const foldBlocks = (canonical.blocks ?? [])
          .filter((b) => b.kind === "fold")
          .map((b) => b.block);
        const beatFolds = (canonical.grimoireBeats ?? []).flatMap(
          (gb) => gb.extracted?.inlineFoldBlocks ?? [],
        );
        const cardDetailsIntact =
          canonical.prose.includes("角色卡自带的样式折叠卡片") ||
          [...foldBlocks, ...beatFolds].some((b) => b.body.includes("角色卡自带的样式折叠卡片"));
        assert.ok(
          cardDetailsIntact,
          "grimoire: card-authored styled <details class=\"card-status-box\"> must stay intact in prose/fold blocks",
        );
      }
    }

    // Regression: MVU unclosed `<UpdateVariable>` cleanup regex + `<StatusPlaceHolderImpl/>`
    // must NEVER match backtick-quoted tags inside `<comment>` and swallow `</comment>` into prose
    // (reproduces `女神堕落系统` + `Meowssiah-2.1.9-3` node 5 live leak), AND unclosed trailing
    // `<comment>` truncated by `max_tokens` must route to `presetMetaNotes` instead of leaking.
    {
      const mvuScripts = [
        {
          id: "mvu_unclosed_cleanup",
          name: "去除未闭合变量更新标签",
          enabled: true,
          markdownOnly: true,
          promptOnly: false,
          placement: ["ai_output"],
          findRegex: "/<UpdateVariable(?:variable)?>(?!.*<\\/UpdateVariable(?:variable)?>)\\s*(.*)\\s*$/gsi",
          replaceString: "",
        },
        {
          id: "mvu_closed_cleanup",
          name: "去除已闭合变量更新标签",
          enabled: true,
          markdownOnly: true,
          promptOnly: false,
          placement: ["ai_output"],
          findRegex: "/<UpdateVariable(?:variable)?>[\\s\\S]*?<\\/UpdateVariable(?:variable)?>/gi",
          replaceString: "",
        },
        {
          id: "mvu_status_placeholder",
          name: "状态栏占位符",
          enabled: true,
          markdownOnly: true,
          promptOnly: false,
          placement: ["ai_output"],
          findRegex: "/<StatusPlaceHolderImpl\\/>/g",
          replaceString: "<html><body><div class='goddess-status'>女神状态面板</div></body></html>",
        },
      ];
      const goddessMeowRaw = [
        "夜雨顺着琉璃瓦檐滴落，她抬眸看向阶下灯火。",
        "",
        "<options>",
        "<option>迎上前去接过伞柄</option>",
        "<option>退后半步保持距离</option>",
        "</options>",
        "<summary>雨夜回廊重逢，双方暂未摊牌。</summary>",
        "<StatusPlaceHolderImpl/>",
        "<UpdateVariable>",
        "_.set('女神状态.好感度', 42);",
        "</UpdateVariable>",
        "<comment>",
        "喵呜~本喵把这轮写得超细致啦！...最后也补全了 `<options>`、`<summary>`、`<StatusPlaceHolderImpl/>` 和严谨的 `<UpdateVariable>` 啦~ 大快朵颐地期待人类大人的下一轮指令和草莓味小鱼干喵！",
        "</comment>",
      ].join("\n");

      const canonicalGoddess = turnPipeMod52.buildCanonicalTheaterTurn({
        pipeline: "tavern_compat",
        rawSource: goddessMeowRaw,
        scripts: mvuScripts,
        statData: null,
        isStreaming: false,
      });
      assert.ok(
        canonicalGoddess.prose.includes("夜雨顺着琉璃瓦檐滴落"),
        "tavern_compat: story prose must be preserved intact",
      );
      assert.ok(
        !canonicalGoddess.prose.includes("喵呜~") &&
          !canonicalGoddess.prose.includes("小鱼干") &&
          !canonicalGoddess.prose.includes("<comment"),
        `tavern_compat: <comment> OOC text must NOT leak into prose, got: ${canonicalGoddess.prose}`,
      );
      const commentNote = (canonicalGoddess.presetMetaNotes ?? []).find(
        (n) => n.label === "作者附注" && n.kind === "comment",
      );
      assert.ok(
        commentNote &&
          commentNote.content.includes("喵呜~本喵把这轮写得超细致啦！") &&
          commentNote.content.includes("`<UpdateVariable>`") &&
          commentNote.content.includes("`<StatusPlaceHolderImpl/>`") &&
          commentNote.content.includes("草莓味小鱼干喵！"),
        `tavern_compat: presetMetaNotes must capture full 作者附注 with backtick-quoted \`<UpdateVariable>\` intact, got: ${JSON.stringify(commentNote)}`,
      );
      const summaryNote = (canonicalGoddess.presetMetaNotes ?? []).find(
        (n) => n.label === "本幕小结" && n.kind === "summary",
      );
      assert.ok(
        summaryNote && summaryNote.content.includes("雨夜回廊重逢"),
        `tavern_compat: presetMetaNotes must capture standalone <summary> before MVU regexes, got: ${JSON.stringify(summaryNote)}`,
      );
      assert.equal(
        canonicalGoddess.statusWidgets.length,
        1,
        "tavern_compat: card <StatusPlaceHolderImpl/> widget must still mount cleanly",
      );

      // Defense-in-depth: truncated unclosed trailing `<comment>` (e.g. max_tokens cutoff)
      // must be captured into `presetMetaNotes`, while inline backtick `` `<comment>` `` in prose stays intact.
      const truncatedCommentRaw = [
        "他在手记里标注了 `<comment>` 示例标签，随后合上书页。",
        "",
        "<comment>",
        "喵呜~本喵刚写到这里就被 max_tokens 截断了",
      ].join("\n");
      const canonicalTruncated = turnPipeMod52.buildCanonicalTheaterTurn({
        pipeline: "tavern_compat",
        rawSource: truncatedCommentRaw,
        scripts: mvuScripts,
        statData: null,
        isStreaming: false,
      });
      assert.ok(
        canonicalTruncated.prose.includes("`<comment>`") &&
          !canonicalTruncated.prose.includes("喵呜~"),
        `tavern_compat: unclosed trailing <comment> must not leak into prose while keeping inline backtick \`<comment>\`, got: ${canonicalTruncated.prose}`,
      );
      assert.ok(
        (canonicalTruncated.presetMetaNotes ?? []).some(
          (n) => n.label === "作者附注" && n.content.includes("max_tokens 截断"),
        ),
        `tavern_compat: unclosed trailing <comment> body must be captured in presetMetaNotes, got: ${JSON.stringify(canonicalTruncated.presetMetaNotes)}`,
      );
    }
  }

  // 53. Bundle S Invariants (Universal 3-Theme Icon-Rich Fallback Status Bar + Two-Level Interactive SVG Map + 100% Pure Prose ChapterBar Meta Trigger)
  {
    const chapterBarSrc53 = readFileSync(chapterBarPath, "utf8");
    const tavernRendererSrc53 = readFileSync(tavernCompatRendererPath, "utf8");
    const grimoireRendererSrc53 = readFileSync(grimoireRendererPath, "utf8");
    const universalStatusBarPath53 = join(
      webRoot,
      "src",
      "UI",
      "Theater",
      "renderers",
      "TheaterUniversalStatusBar.tsx",
    );
    const universalMapPath53 = join(
      webRoot,
      "src",
      "UI",
      "Theater",
      "renderers",
      "TheaterUniversalMap.tsx",
    );
    const domainUniversalStatePath53 = join(
      webRoot,
      "..",
      "crates",
      "core",
      "src",
      "domain",
      "stage",
      "universal_state.rs",
    );

    assert.ok(existsSync(universalStatusBarPath53), "TheaterUniversalStatusBar.tsx must exist");
    assert.ok(existsSync(universalMapPath53), "TheaterUniversalMap.tsx must exist");
    assert.ok(existsSync(domainUniversalStatePath53), "Rust domain/stage/universal_state.rs must exist");

    const universalStatusBarSrc53 = readFileSync(universalStatusBarPath53, "utf8");
    const universalMapSrc53 = readFileSync(universalMapPath53, "utf8");
    const domainUniversalStateSrc53 = readFileSync(domainUniversalStatePath53, "utf8");

    // 53a. ChapterBar pure-prose preset meta trigger & popover
    assert.match(
      chapterBarSrc53,
      /data-testid="chapter-preset-meta-btn"/,
      "TheaterChapterBar.tsx must expose data-testid='chapter-preset-meta-btn'",
    );
    assert.match(
      chapterBarSrc53,
      /data-testid="chapter-preset-meta-popover"/,
      "TheaterChapterBar.tsx must expose data-testid='chapter-preset-meta-popover'",
    );

    // 53b. 100% pure prose zone (zero <TheaterPresetMetaRail in renderers) + Universal Status Bar mounts
    assert.doesNotMatch(
      tavernRendererSrc53,
      /<TheaterPresetMetaRail\b/,
      "TavernCompatRenderer.tsx must NOT mount <TheaterPresetMetaRail inside prose",
    );
    assert.doesNotMatch(
      grimoireRendererSrc53,
      /<TheaterPresetMetaRail\b/,
      "GrimoirePageRenderer.tsx must NOT mount <TheaterPresetMetaRail inside prose",
    );
    assert.match(
      tavernRendererSrc53,
      /<TheaterUniversalStatusBar\b/,
      "TavernCompatRenderer.tsx must mount <TheaterUniversalStatusBar directly below prose",
    );
    assert.match(
      grimoireRendererSrc53,
      /<TheaterUniversalStatusBar\b/,
      "GrimoirePageRenderer.tsx must mount <TheaterUniversalStatusBar directly below prose",
    );

    // 53c. Universal Status Bar & Two-Level SVG Map contracts + zero raw emoji glyphs
    const rawEmojiRe53 = /[\u{1F300}-\u{1FAFF}]/u;
    assert.match(
      universalStatusBarSrc53,
      /data-testid="universal-status-bar"/,
      "TheaterUniversalStatusBar.tsx must expose data-testid='universal-status-bar'",
    );
    for (const tabId of ["characters", "scene", "relations", "map"]) {
      const hasLiteralOrTemplate =
        universalStatusBarSrc53.includes(`universal-tab-${tabId}`) ||
        (universalStatusBarSrc53.includes('data-testid={`universal-tab-${') &&
          universalStatusBarSrc53.includes(`"${tabId}"`));
      assert.ok(
        hasLiteralOrTemplate,
        `TheaterUniversalStatusBar.tsx must expose data-testid="universal-tab-${tabId}"`,
      );
    }
    assert.ok(
      !rawEmojiRe53.test(universalStatusBarSrc53),
      "TheaterUniversalStatusBar.tsx must contain ZERO raw emoji glyphs ([\\u{1F300}-\\u{1FAFF}])",
    );
    assert.match(
      universalMapSrc53,
      /data-testid="universal-interactive-map"/,
      "TheaterUniversalMap.tsx must expose data-testid='universal-interactive-map'",
    );
    assert.ok(
      !rawEmojiRe53.test(universalMapSrc53),
      "TheaterUniversalMap.tsx must contain ZERO raw emoji glyphs ([\\u{1F300}-\\u{1FAFF}])",
    );

    // 53d. Composer quick toggle + single event stream wiring (zero duplicate listener in TheaterWindow)
    assert.match(
      composerToolbarSrc,
      /data-testid="composer-universal-status-toggle"/,
      "TheaterComposerToolbar.tsx must expose data-testid='composer-universal-status-toggle'",
    );
    assert.match(
      eventStreamSrc,
      /universal_state_updated[\s\S]{0,160}theater-universal-state-updated|theater-universal-state-updated[\s\S]{0,160}universal_state_updated/,
      "useTheaterEventStream.ts must handle universal_state_updated / theater-universal-state-updated",
    );
    assert.doesNotMatch(
      windowSrc,
      /safeListen<[\s\S]{0,200}"theater-universal-state-updated"|safeListen\(\s*"theater-universal-state-updated"/,
      "TheaterWindow.tsx must have zero duplicate safeListen(...theater-universal-state-updated)",
    );

    // 53e. Rust domain exports & executable TS helper verification
    assert.match(
      domainUniversalStateSrc53,
      /pub\s+fn\s+infer_universal_theme\b/,
      "Rust domain/stage/universal_state.rs must export infer_universal_theme",
    );
    assert.match(
      domainUniversalStateSrc53,
      /pub\s+fn\s+apply_universal_state_patch\b/,
      "Rust domain/stage/universal_state.rs must export apply_universal_state_patch",
    );
    assert.match(
      domainUniversalStateSrc53,
      /pub\s+fn\s+format_universal_state_d2_projection\b/,
      "Rust domain/stage/universal_state.rs must export format_universal_state_d2_projection",
    );
    assert.equal(
      api.inferUniversalStatusTheme({ name: "修仙宗门", description: "筑基元婴渡劫飞升" }, []),
      "xianxia",
      "inferUniversalStatusTheme must detect xianxia cards",
    );
    assert.equal(
      api.inferUniversalStatusTheme({ name: "艾尔登魔导院", description: "精灵法师与圣骑士魔导书" }, []),
      "fantasy",
      "inferUniversalStatusTheme must detect fantasy cards",
    );
    assert.equal(
      api.inferUniversalStatusTheme({ name: "都市公寓", description: "写字楼与咖啡馆日常" }, []),
      "modern",
      "inferUniversalStatusTheme must detect modern cards",
    );
  }

  // 54. Post-Release Polish — Scheme 1: Generalized Display-Tag Tolerance Repair
  // (Dynamic declared-tag inspection, pre-regex fullwidth bracket/pipe normalization,
  //  and single-retry post-regex off-by-1 single-line pipe padding — zero card hardcoding)
  {
    const turnPipeMod54 = await import(
      `${pathToFileURL(join(tempDir, "theaterTurnPipeline.mjs")).href}?t=${Date.now()}`
    );

    const cardBracketScripts = [
      {
        id: "rx_sys_54",
        name: "系统播报与警告",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/\\[SYS\\][ \\t]*([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^\\r\\n]+?)[ \\t]*\\[\\/SYS\\]/g",
        replaceString:
          '<style>.gds-sys-card{padding:8px}</style><div class="gds-sys-card"><b>$1</b><span>$2</span><p>$3</p></div>',
      },
      {
        id: "rx_quest_stage_54",
        name: "任务与副本面板",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex:
          "/\\[QUEST\\][ \\t]*([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^|\\r\\n]+?)[ \\t]*\\[\\/QUEST\\]|\\[STAGE\\][ \\t]*([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^\\r\\n]+?)[ \\t]*\\[\\/STAGE\\]/g",
        replaceString:
          '<style>.gds-qst-wrap{padding:8px}</style><div class="gds-qst-wrap" data-empty="$1" data-s-empty="$8"><div class="gds-qst-box"><h4>$1</h4><span>$2/$3/$4/$5</span><p>$6</p><em>$7</em></div><div class="gds-stg-box">$8|$9|$10|$11|$12</div></div>',
      },
      {
        id: "rx_shop_54",
        name: "积分商城面板",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/\\[SHOP\\][ \\t\\r\\n]*([^|\\r\\n]+)\\|(\\d+)[\\r\\n]+([\\s\\S]*?)\\[\\/SHOP\\]/g",
        replaceString: '<style>.gds-shop{padding:8px}</style><div class="gds-shop">$1 ($2): $3</div>',
      },
      {
        id: "rx_chat_forum_54",
        name: "手机私聊与论坛",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex:
          "/\\[CHAT\\][ \\t\\r\\n]*([^|\\r\\n]+)\\|([^\\r\\n]+)[\\r\\n]+([\\s\\S]*?)\\[\\/CHAT\\]|\\[FORUM\\][ \\t\\r\\n]*([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^\\r\\n]+)[\\r\\n]+([^\\r\\n]+)[\\r\\n]+([\\s\\S]*?)\\[\\/FORUM\\]/g",
        replaceString: '<style>.gds-net-wrap{padding:8px}</style><div class="gds-net-wrap">$1|$4</div>',
      },
      {
        id: "rx_cg_54",
        name: "角色立绘与体位CG画框",
        enabled: true,
        markdownOnly: false,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex:
          "/\\[CG\\][ \\t]*{?([^|\\r\\n}\\]]+?)}?[ \\t]*(?:\\|[ \\t]*{?([^|\\r\\n}\\]]+?)}?)?(?:\\|[ \\t]*{?([a-zA-Z0-9_]+)}?)?[ \\t]*\\[\\/CG\\]/g",
        replaceString: '<div class="gds-cg-card">$1|$2|$3</div>',
      },
      {
        id: "rx_prompt_only_54",
        name: "对AI隐藏扩展面板标记",
        enabled: true,
        markdownOnly: false,
        promptOnly: true,
        placement: ["ai_output"],
        findRegex: "/\\[SECRET\\]([^|\\r\\n]+)\\|([^|\\r\\n]+)\\[\\/SECRET\\]/g",
        replaceString: "",
      },
      {
        id: "rx_disabled_54",
        name: "禁用规则",
        enabled: false,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/\\[OFF\\]([^|\\r\\n]+)\\|([^|\\r\\n]+)\\[\\/OFF\\]/g",
        replaceString: "<div>$1</div>",
      },
    ];

    // 54a. Dynamic declared-tag inspector counts exact required pipes and separates single-line vs multi-line/optional
    const specs54 = turnPipeMod54.extractDeclaredDisplayBracketTagSpecs(cardBracketScripts, 0);
    const specMap54 = new Map(specs54.map((s) => [s.tagName, s.expectedPipes]));
    assert.equal(specMap54.get("SYS"), 2, "SYS must dynamically declare expectedPipes === 2");
    assert.equal(specMap54.get("QUEST"), 6, "QUEST must dynamically declare expectedPipes === 6");
    assert.equal(specMap54.get("STAGE"), 4, "STAGE must dynamically declare expectedPipes === 4");
    assert.equal(specMap54.get("SHOP"), null, "Multi-line SHOP must declare expectedPipes === null");
    assert.equal(specMap54.get("CHAT"), null, "Multi-line CHAT must declare expectedPipes === null");
    assert.equal(specMap54.get("FORUM"), null, "Multi-line FORUM must declare expectedPipes === null");
    assert.equal(specMap54.get("CG"), null, "Optional-pipe CG must declare expectedPipes === null");
    assert.equal(specMap54.has("SECRET"), false, "promptOnly && !markdownOnly script must NOT be declared");
    assert.equal(specMap54.has("OFF"), false, "disabled script must NOT be declared");

    // 54b. End-to-end TavernCompat regression covering (a) fullwidth 【SYS】, (b) fullwidth 【QUEST】,
    // (c) Node 24 6-field off-by-1 [QUEST], and (d) undeclared brackets + fenced/inline code untouched
    const polishRaw54 = [
      "走廊尽头的吊灯微微晃动。",
      "",
      "【SYS】播报｜数值结算｜叮——新手连环任务完成[/SYS]",
      "",
      "【QUEST】新手连环任务·第二环｜1｜柳若曦｜10分钟｜10｜请展示你的诚意｜已完成[/QUEST]",
      "",
      "[QUEST]沈清的新手礼·第二环|2|沈清|20分钟|30|既已承认母犬编号，便需在接下来的二十分钟内保持屈膝姿态于掌控者视野。[/QUEST]",
      "",
      "旁白中出现【普通括号】甲｜乙【/普通括号】与行内示例 `【SYS】示例｜不改｜原文[/SYS]`。",
      "",
      "```",
      "【QUEST】代码块内示例｜1｜角色｜10分钟｜10｜保持原样｜未完成[/QUEST]",
      "[QUEST]代码块六字段|2|沈清|20分钟|30|绝不可被补齐[/QUEST]",
      "```",
    ].join("\n");

    const turn54 = turnPipeMod54.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: polishRaw54,
      scripts: cardBracketScripts,
      statData: null,
      isStreaming: false,
    });

    const widgetHtmls54 = turn54.inlineWidgets.map((w) => w.html);
    assert.equal(
      turn54.inlineWidgets.length,
      3,
      `Expected 3 rendered inline widgets ([SYS], fullwidth [QUEST], repaired 6-field [QUEST]), got ${turn54.inlineWidgets.length}`,
    );
    assert.ok(
      widgetHtmls54.some(
        (h) => h.includes('class="gds-sys-card"') && h.includes("叮——新手连环任务完成"),
      ),
      "(a) Fullwidth 【SYS】...｜...[/SYS] must normalize and render into <div class='gds-sys-card'>",
    );
    assert.ok(
      widgetHtmls54.some(
        (h) =>
          h.includes('class="gds-qst-wrap"') &&
          h.includes("新手连环任务·第二环") &&
          h.includes("柳若曦") &&
          h.includes("已完成"),
      ),
      "(b) Fullwidth 【QUEST】...｜...[/QUEST] must normalize and render into <div class='gds-qst-wrap'>",
    );
    assert.ok(
      widgetHtmls54.some(
        (h) =>
          h.includes('class="gds-qst-wrap"') &&
          h.includes("沈清的新手礼·第二环") &&
          h.includes("于掌控者视野。") &&
          h.includes("<em>—</em>"),
      ),
      "(c) Node 24 6-field [QUEST] (5 pipes vs 6 expected) must pad '|—' and render into <div class='gds-qst-wrap'>",
    );

    // Strip the fenced code block & inline code span before asserting zero raw tag leaks in prose
    const proseWithoutCode54 = turn54.prose
      .replace(/```[\s\S]*?```/g, "")
      .replace(/`[^`\r\n]+`/g, "");
    assert.ok(
      !proseWithoutCode54.includes("【SYS】") &&
        !proseWithoutCode54.includes("[SYS]") &&
        !proseWithoutCode54.includes("【QUEST】") &&
        !proseWithoutCode54.includes("[QUEST]"),
      `Rendered prose outside code blocks must have 0 raw 【SYS】/【QUEST】/[QUEST] leaks, got: ${proseWithoutCode54}`,
    );

    // (d) Undeclared brackets, inline code, and fenced code blocks must remain 100% untouched
    assert.ok(
      turn54.prose.includes("【普通括号】甲｜乙【/普通括号】"),
      "(d) Undeclared fullwidth bracket tags must remain 100% untouched",
    );
    assert.ok(
      turn54.prose.includes("`【SYS】示例｜不改｜原文[/SYS]`"),
      "(d) Inline code span containing declared tag must remain 100% untouched",
    );
    assert.ok(
      turn54.prose.includes("【QUEST】代码块内示例｜1｜角色｜10分钟｜10｜保持原样｜未完成[/QUEST]"),
      "(d) Fenced code block containing fullwidth 【QUEST】 must remain 100% untouched",
    );
    assert.ok(
      turn54.prose.includes("[QUEST]代码块六字段|2|沈清|20分钟|30|绝不可被补齐[/QUEST]"),
      "(d) Fenced code block containing 6-field [QUEST] must remain 100% untouched without '|—' padding",
    );

    // 54c. Off-by-2+ tags must NOT be padded (strictly off-by-1 only)
    const offByTwoRaw54 = "[QUEST]字段一|字段二|字段三|字段四|字段五[/QUEST]";
    const offByTwoRepair54 = turnPipeMod54.repairUnconsumedSingleLineBracketTags(
      offByTwoRaw54,
      specs54,
    );
    assert.equal(
      offByTwoRepair54.repairedCount,
      0,
      "Off-by-2 tag (4 pipes vs 6 expected) must NOT be padded",
    );
    assert.equal(offByTwoRepair54.text, offByTwoRaw54);

    // 54d. Mixed square/angle delimiter typos on declared bracket tags (e.g. [CG]...[/CG>,
    // [CG]...</CG>, [QUEST]...[/QUEST>, <SYS]...[/SYS]) must normalize & render cleanly while
    // pure <CG>xml</CG> XML/HTML tags are NEVER converted to [CG].
    assert.equal(
      turnPipeMod54.normalizeDeclaredFullwidthBracketTags(
        "[CG]柳若曦|SFW|4trix0[/CG>",
        specs54,
      ),
      "[CG]柳若曦|SFW|4trix0[/CG]",
      "Mixed [/CG> typo must normalize to [CG]...[/CG]",
    );
    assert.equal(
      turnPipeMod54.normalizeDeclaredFullwidthBracketTags(
        "[CG]柳若曦|SFW|4trix0</CG>",
        specs54,
      ),
      "[CG]柳若曦|SFW|4trix0[/CG]",
      "Mixed </CG> typo must normalize to [CG]...[/CG]",
    );
    assert.equal(
      turnPipeMod54.normalizeDeclaredFullwidthBracketTags(
        "<SYS]播报|级别|内容[/SYS]",
        specs54,
      ),
      "[SYS]播报|级别|内容[/SYS]",
      "Mixed <SYS] typo must normalize to [SYS]...[/SYS]",
    );
    assert.equal(
      turnPipeMod54.normalizeDeclaredFullwidthBracketTags(
        "[QUEST]一|二|三|四|五|六|七[/QUEST>",
        specs54,
      ),
      "[QUEST]一|二|三|四|五|六|七[/QUEST]",
      "Mixed [/QUEST> typo must normalize to [QUEST]...[/QUEST]",
    );
    assert.equal(
      turnPipeMod54.normalizeDeclaredFullwidthBracketTags(
        "<CG>xml</CG>",
        specs54,
      ),
      "<CG>xml</CG>",
      "Pure XML/HTML <CG>xml</CG> must NEVER be converted to [CG]",
    );

    const mixedDelimRaw54 = [
      "走廊灯光斜落下来。",
      "",
      "[CG]柳若曦|SFW|4trix0[/CG>",
      "",
      "[CG]柳若曦|SFW|4trix0</CG>",
      "",
      "<SYS]播报|系统提示|混合括号修复完成[/SYS]",
      "",
      "<CG>xml</CG>",
    ].join("\n");

    const turn54d = turnPipeMod54.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: mixedDelimRaw54,
      scripts: cardBracketScripts,
      statData: null,
      isStreaming: false,
    });

    const cgLightBlocks54d = turn54d.blocks.filter(
      (b) =>
        b.kind === "light_html" &&
        b.html.includes('class="gds-cg-card"') &&
        b.html.includes("柳若曦|SFW|4trix0"),
    );
    assert.equal(
      cgLightBlocks54d.length,
      2,
      `Both [CG]柳若曦|SFW|4trix0[/CG> and [CG]柳若曦|SFW|4trix0</CG> must render into <div class="gds-cg-card"> via real 角色立绘与体位CG画框 regex (md=false, pr=false), got ${cgLightBlocks54d.length}`,
    );
    assert.ok(
      turn54d.inlineWidgets.some(
        (w) => w.html.includes('class="gds-sys-card"') && w.html.includes("混合括号修复完成"),
      ),
      "Mixed <SYS]...[/SYS] must render into <div class='gds-sys-card'>",
    );
    const proseWithoutPureXml54d = turn54d.prose.replace("<CG>xml</CG>", "");
    assert.ok(
      !proseWithoutPureXml54d.includes("[CG]") &&
        !proseWithoutPureXml54d.includes("[/CG>") &&
        !proseWithoutPureXml54d.includes("</CG>") &&
        !proseWithoutPureXml54d.includes("<SYS]"),
      `Rendered prose must have 0 raw [CG]/[/CG>/</CG>/<SYS] leaks, got: ${turn54d.prose}`,
    );
    assert.ok(
      !turn54d.blocks.some(
        (b) =>
          b.kind === "light_html" &&
          b.html.includes('class="gds-cg-card"') &&
          b.html.includes("xml"),
      ),
      "Pure <CG>xml</CG> must NOT be normalized into [CG] or rendered as a CG card",
    );
    assert.ok(
      turn54d.prose.includes("<CG>xml</CG>"),
      "Pure <CG>xml</CG> must remain intact in prose",
    );
  }

  // 55. Post-`</game>` untagged OOC leak regression (Node 33):
  // Any leftover plain text strictly after a closed substantial `<game>...</game>` block that
  // contains post-game protocol blocks (`<options>`, `<summary>`, `<comment>`, `<UpdateVariable>`,
  // `<StatusPlaceHolderImpl/>`, etc.) must be routed into `presetMetaNotes` (`作者附注`) instead
  // of leaking into story `prose`, while keeping status & inline widgets cleanly mounted.
  {
    const turnPipeMod55 = await import(
      `${pathToFileURL(join(tempDir, "theaterTurnPipeline.mjs")).href}?t=${Date.now()}`
    );

    const node33Scripts = [
      {
        id: "rx_cg_55",
        name: "角色立绘与体位CG画框",
        enabled: true,
        markdownOnly: false,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex:
          "/\\[CG\\][ \\t]*{?([^|\\r\\n}\\]]+?)}?[ \\t]*(?:\\|[ \\t]*{?([^|\\r\\n}\\]]+?)}?)?(?:\\|[ \\t]*{?([a-zA-Z0-9_]+)}?)?[ \\t]*\\[\\/CG\\]/g",
        replaceString: '<div class="gds-cg-card">$1|$2|$3</div>',
      },
      {
        id: "rx_status_55",
        name: "卡内状态栏",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<StatusPlaceHolderImpl\\s*\\/?>/gi",
        replaceString:
          '<style>.node33-status{padding:8px}</style><div class="node33-status">STATUS OK</div>',
      },
    ];

    const node33StoryBody =
      "大厅里的水晶吊灯在夜风中轻微摇晃，空气里还残留着淡淡的红茶香气。你抬手示意她停在原地，目光平静地扫过桌上的记录册与窗边拉开的帷幕，房间里一时只剩下挂钟规律的滴答声。";
    const node33Ooc =
      "喵呜！本喵先理顺了现场局势，决定紧接着猛扇一巴掌立威，同时严格对齐所有卡片、变量更新和角色性格细节喵！";
    const node33Raw = [
      `<game>${node33StoryBody}\n\n[CG]柳若曦|NSFW|k1xyzw[/CG]</game>`,
      "<options><option>选项1</option></options>",
      "<summary>本轮事件链</summary>",
      "<StatusPlaceHolderImpl/>",
      "<UpdateVariable>_.set('a', 1);</UpdateVariable>",
      "<comment>正常附注内容</comment>",
      node33Ooc,
    ].join("\n");

    // 55a. TavernCompat finalized turn: exact Node 33 reproduction
    const turn55Tavern = turnPipeMod55.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: node33Raw,
      scripts: node33Scripts,
      statData: { a: 1 },
      isStreaming: false,
    });

    assert.ok(
      turn55Tavern.prose.includes(node33StoryBody),
      "Node 33 prose must preserve story text inside <game>...</game>",
    );
    assert.ok(
      !turn55Tavern.prose.includes("本喵先理顺了现场局势") &&
        !turn55Tavern.prose.includes("细节喵！"),
      `Node 33 post-</game> untagged OOC must NOT leak into prose, got: ${turn55Tavern.prose}`,
    );
    assert.ok(
      !turn55Tavern.prose.includes("@@ELAINA_POST_GAME_BOUNDARY@@"),
      "Post-game boundary sentinel must never leak into prose",
    );
    assert.ok(
      turn55Tavern.blocks.some(
        (b) =>
          b.kind === "light_html" &&
          b.html.includes('class="gds-cg-card"') &&
          b.html.includes("柳若曦|NSFW|k1xyzw"),
      ),
      "In-game [CG] tag inside <game> must still render cleanly",
    );
    const summaryNote55 = turn55Tavern.presetMetaNotes.find(
      (n) => n.label === "本幕小结" && n.kind === "summary",
    );
    const commentNote55 = turn55Tavern.presetMetaNotes.find(
      (n) => n.label === "作者附注" && n.kind === "comment",
    );
    assert.ok(
      summaryNote55 && summaryNote55.content.includes("本轮事件链"),
      "presetMetaNotes must capture 本幕小结",
    );
    assert.ok(
      commentNote55 &&
        commentNote55.content.includes("正常附注内容") &&
        commentNote55.content.includes("本喵先理顺了现场局势"),
      `presetMetaNotes 作者附注 must merge both <comment> and post-</game> stray OOC, got: ${commentNote55?.content}`,
    );
    assert.equal(
      turn55Tavern.statusWidgets.length,
      1,
      "<StatusPlaceHolderImpl/> status widget after </game> must remain mounted cleanly",
    );
    assert.deepEqual(
      turn55Tavern.nativeSparks,
      ["选项1"],
      "<options> after </game> must still harvest into nativeSparks",
    );

    // 55b. Grimoire finalized turn: same Node 33 input must also route post-</game> OOC to presetMetaNotes
    const turn55Grimoire = turnPipeMod55.buildCanonicalTheaterTurn({
      pipeline: "grimoire",
      rawSource: node33Raw,
      scripts: node33Scripts,
      statData: { a: 1 },
      isStreaming: false,
    });
    assert.ok(
      turn55Grimoire.prose.includes(node33StoryBody),
      "Grimoire must preserve story text inside <game>...</game>",
    );
    assert.ok(
      !turn55Grimoire.prose.includes("本喵先理顺了现场局势") &&
        !turn55Grimoire.prose.includes("细节喵！"),
      `Grimoire prose must NOT leak post-</game> OOC, got: ${turn55Grimoire.prose}`,
    );
    const grimoireComment55 = turn55Grimoire.presetMetaNotes.find(
      (n) => n.label === "作者附注" && n.kind === "comment",
    );
    assert.ok(
      grimoireComment55 &&
        grimoireComment55.content.includes("正常附注内容") &&
        grimoireComment55.content.includes("本喵先理顺了现场局势"),
      "Grimoire presetMetaNotes 作者附注 must merge <comment> and post-</game> stray OOC",
    );

    // 55c. Variant without <comment> tag: creates a fresh 作者附注 note & keeps post-game inline HTML widgets
    const postGameWidgetRaw = [
      `<game>${node33StoryBody}</game>`,
      "<options><option>继续追问</option></options>",
      "<demo_footer>页脚卡片内容</demo_footer>",
      "顺手补一句作者碎碎念：本轮节奏控制得很好喵！",
    ].join("\n");
    const turn55Widget = turnPipeMod55.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: postGameWidgetRaw,
      scripts: [
        {
          id: "rx_footer_55",
          name: "页脚交互卡",
          enabled: true,
          markdownOnly: true,
          promptOnly: false,
          placement: ["ai_output"],
          findRegex: "/<demo_footer>([\\s\\S]*?)<\\/demo_footer>/gi",
          replaceString: '<style>.ft{padding:6px}</style><div class="ft">$1</div>',
        },
      ],
      statData: null,
      isStreaming: false,
    });
    assert.ok(
      !turn55Widget.prose.includes("作者碎碎念"),
      "Stray post-</game> OOC without <comment> must not enter prose",
    );
    assert.equal(
      turn55Widget.inlineWidgets.length,
      1,
      "Post-</game> inline HTML widget must still be preserved and mounted",
    );
    assert.ok(
      turn55Widget.presetMetaNotes.some(
        (n) =>
          n.label === "作者附注" &&
          n.kind === "comment" &&
          n.content.includes("顺手补一句作者碎碎念"),
      ),
      "Stray post-</game> OOC without existing <comment> must create a new 作者附注 note",
    );

    // 55d. Zero-false-positive guards:
    // (1) No protocol blocks after </game> -> trailing prose stays in prose
    const noProtocolAfterGameRaw = `<game>${node33StoryBody}</game>\n\n窗外忽然落下一阵细雨，远处的钟楼敲响了整点。`;
    const turn55NoProto = turnPipeMod55.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: noProtocolAfterGameRaw,
      scripts: [],
      statData: null,
      isStreaming: false,
    });
    assert.ok(
      turn55NoProto.prose.includes("窗外忽然落下一阵细雨"),
      "Without post-game protocol blocks, prose after </game> must NOT be stripped",
    );

    // (2) Tiny <game> (< 60 non-whitespace chars) -> never triggers
    const tinyGameRaw =
      "<game>短短一句。</game>\n<options><option>选项1</option></options>\n这里是紧随其后的正文，不应被误杀。";
    const turn55Tiny = turnPipeMod55.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: tinyGameRaw,
      scripts: [],
      statData: null,
      isStreaming: false,
    });
    assert.ok(
      turn55Tiny.prose.includes("这里是紧随其后的正文"),
      "Tiny <game> block (< 60 non-whitespace chars) must never trigger post-game OOC stripping",
    );

    // (3) Backtick-quoted `</game>` inside <comment> must not break boundary detection
    const backtickCloseInCommentRaw = [
      `<game>${node33StoryBody}</game>`,
      "<options><option>选项A</option></options>",
      "<comment>记得始终闭合 `</game>` 标签哦</comment>",
      "额外附言：未包裹的尾部碎碎念。",
    ].join("\n");
    const turn55Backtick = turnPipeMod55.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: backtickCloseInCommentRaw,
      scripts: [],
      statData: null,
      isStreaming: false,
    });
    assert.ok(
      !turn55Backtick.prose.includes("未包裹的尾部碎碎念"),
      "Quoted `</game>` inside <comment> must not prevent post-</game> stray OOC folding",
    );
    assert.ok(
      turn55Backtick.presetMetaNotes.some(
        (n) =>
          n.label === "作者附注" &&
          n.content.includes("记得始终闭合 `</game>` 标签哦") &&
          n.content.includes("未包裹的尾部碎碎念"),
      ),
      "Both <comment> (with backtick `</game>`) and trailing OOC must fold cleanly into 作者附注",
    );
  }

  // 56. Node 40 Generalized Display-Tag Repairs (`[/TAG]...[/TAG]` duplicate-slash opener &
  // accidental newlines inside unconsumed single-line pipe tags -> `<br>`) + honest cache cost guard.
  {
    const turnPipeMod56 = await import(
      `${pathToFileURL(join(tempDir, "theaterTurnPipeline.mjs")).href}?t=${Date.now()}`
    );

    const node40Scripts = [
      {
        id: "rx_sys_56",
        name: "系统播报与警告",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/\\[SYS\\][ \\t]*([^|\\r\\n]+)\\|([^|\\r\\n]+)\\|([^\\r\\n]+?)[ \\t]*\\[\\/SYS\\]/g",
        replaceString:
          '<style>.gds-sys-card{padding:8px}</style><div class="gds-sys-card"><b>$1</b><span>$2</span><p>$3</p></div>',
      },
    ];
    const specs56 = turnPipeMod56.extractDeclaredDisplayBracketTagSpecs(node40Scripts, 0);

    const node40Raw = [
      "灯光静静落在大理石地面上。",
      "",
      "[/SYS]播报|认主权限说明|叮——二号女神玩家「沈清」正式晋升【认主】阶段，已解锁核心权限如下：",
      "1. 【忠犬庇护】：认主玩家奴性达到 60 以上...",
      "2. 【跨角色献礼】：...",
      "3. 【幻空间 与后继铺垫】：...开启哦~[/SYS]",
    ].join("\n");

    const turn56 = turnPipeMod56.buildCanonicalTheaterTurn({
      pipeline: "tavern_compat",
      rawSource: node40Raw,
      scripts: node40Scripts,
      statData: null,
      isStreaming: false,
    });

    assert.equal(
      turn56.inlineWidgets.length,
      1,
      `Node 40 must normalize and render into 1 inline <div class="gds-sys-card"> widget, got ${turn56.inlineWidgets.length}`,
    );
    const sysHtml56 = turn56.inlineWidgets[0].html;
    assert.ok(
      sysHtml56.includes('<div class="gds-sys-card">') &&
        sysHtml56.includes("<b>播报</b>") &&
        sysHtml56.includes("<span>认主权限说明</span>") &&
        sysHtml56.includes("叮——二号女神玩家「沈清」正式晋升【认主】阶段，已解锁核心权限如下：<br>1. 【忠犬庇护】：认主玩家奴性达到 60 以上...<br>2. 【跨角色献礼】：...<br>3. 【幻空间 与后继铺垫】：...开启哦~"),
      `Node 40 rendered widget must preserve <br> line breaks inside <div class="gds-sys-card">, got: ${sysHtml56}`,
    );
    assert.ok(
      !turn56.prose.includes("[/SYS]") && !turn56.prose.includes("[SYS]"),
      `Node 40 prose must have 0 raw [/SYS]/[SYS] leaks, got: ${turn56.prose}`,
    );

    // 56b. Guards:
    // (1) Valid `[SYS]...[/SYS]` followed by stray `[/SYS]` must NOT rewrite the valid closing tag.
    const strayTrailingClose = "[SYS]播报|标题|内容[/SYS] 后续文本 [/SYS]";
    assert.equal(
      turnPipeMod56.normalizeDeclaredFullwidthBracketTags(strayTrailingClose, specs56),
      strayTrailingClose,
      "Preceding unclosed [SYS] must protect its closing [/SYS] from duplicate-slash rewrite",
    );

    // (2) Valid `[SYS]...[/SYS]` followed by a real duplicate-slash `[/SYS]...[/SYS]` fixes only the second.
    const validThenDup = "[SYS]播报|甲|内容一[/SYS]\n\n[/SYS]播报|乙|内容二[/SYS]";
    assert.equal(
      turnPipeMod56.normalizeDeclaredFullwidthBracketTags(validThenDup, specs56),
      "[SYS]播报|甲|内容一[/SYS]\n\n[SYS]播报|乙|内容二[/SYS]",
      "Valid [SYS]...[/SYS] followed by duplicate-slash [/SYS]...[/SYS] must fix only the second",
    );

    // (3) Duplicate-slash & multi-line tags inside fenced code or inline code stay untouched.
    const codeProtected56 =
      "示例 `[/SYS]播报|行内|不改[/SYS]`\n```\n[/SYS]播报|代码块|第一行\n1. 不改[/SYS]\n```";
    assert.equal(
      turnPipeMod56.normalizeDeclaredFullwidthBracketTags(codeProtected56, specs56),
      codeProtected56,
      "Duplicate-slash tags inside inline code or fenced code must remain untouched",
    );

    // (4) Overlong multi-line (> 2000 chars) must NOT be collapsed.
    const overlongBody56 = `播报|超长|${"甲".repeat(2010)}\n第二行`;
    const overlongTag56 = `[SYS]${overlongBody56}[/SYS]`;
    assert.equal(
      turnPipeMod56.repairUnconsumedSingleLineBracketTags(overlongTag56, specs56).repairedCount,
      0,
      "Multi-line body > 2000 chars must NOT be collapsed by repairUnconsumedSingleLineBracketTags",
    );

    // (5) Multi-line off-by-1 pipe count (1 pipe vs 2 expected) collapses newlines AND pads `|—`.
    const multilineOffBy1 = "[SYS]播报|仅有两段\n1. 列表一\n2. 列表二[/SYS]";
    const repairedOffBy1 = turnPipeMod56.repairUnconsumedSingleLineBracketTags(
      multilineOffBy1,
      specs56,
    );
    assert.equal(repairedOffBy1.repairedCount, 1);
    assert.equal(
      repairedOffBy1.text,
      "[SYS]播报|仅有两段<br>1. 列表一<br>2. 列表二|—[/SYS]",
    );

    // (6) Multi-line with 0 pipes (off by 2) must NOT be repaired.
    const multilineOffBy2 = "[SYS]无竖线\n第二行[/SYS]";
    assert.equal(
      turnPipeMod56.repairUnconsumedSingleLineBracketTags(multilineOffBy2, specs56).repairedCount,
      0,
      "Multi-line tag off by 2 pipes must NOT be repaired",
    );
  }

  // 57. Display regex ordering ([Global, Card, Preset]) & full scrollable error toast
  {
    assert.match(
      windowSrc,
      /const mergedDisplayRegexScripts = useMemo\(\s*\(\) => \[\s*\.\.\.\(theaterSnapshot\?\.regexScripts \?\? \[\]\),\s*\.\.\.\(activeCard\?\.regexScripts \?\? \[\]\),\s*\.\.\.\(activePreset\?\.regexScripts \?\? \[\]\),\s*\]/,
      "mergedDisplayRegexScripts must execute [Global, Card, Preset] so card HTML widgets are captured before preset prose cleanup regexes",
    );
    assert.match(
      windowSrc,
      /const tavernDisplayRegexScripts = useMemo\([\s\S]*?\.\.\.\(theaterSnapshot\?\.regexScripts \?\? \[\]\),\s*\.\.\.\(activeCard\?\.regexScripts \?\? \[\]\),\s*\.\.\.presetScripts,/,
      "tavernDisplayRegexScripts must execute [Global, Card, Preset] before preset cleanup regexes",
    );
    assert.match(
      windowSrc,
      /isErrorNotice\s*\?\s*"min-w-0 flex-1 max-h-\[42vh\] overflow-y-auto whitespace-pre-wrap break-words select-text"/,
      "Error toast in TheaterWindow must render full scrollable selectable error text without line-clamp-2",
    );
    assert.match(
      windowSrc,
      /navigator\.clipboard\?\.writeText\(notice\)/,
      "Error toast in TheaterWindow must offer a 1-click Copy button for full error details",
    );

    const cardStatusScript57 = {
      id: "card_sb_57",
      name: "<user>状态栏",
      enabled: true,
      findRegex: "/<StatusBlock>([\\s\\S]*)<\\/StatusBlock>/",
      replaceString:
        "<!DOCTYPE html><html><body><div id=\"raw\">$1</div><script>window.__sb = document.getElementById('raw').innerText;</script></body></html>",
      placement: ["ai_output"],
      markdownOnly: true,
    };
    const presetCleanupScripts57 = [
      {
        id: "ny_strip_square_57",
        name: "Ny预设一步正则",
        enabled: true,
        findRegex: "/■/g",
        replaceString: "",
        placement: ["ai_output"],
        markdownOnly: true,
      },
      {
        id: "ny_strip_small_57",
        name: "Ny-去除之前的四个选项",
        enabled: true,
        findRegex: "/<small>[\\s\\S]*?<\\/small>/g",
        replaceString: "",
        placement: ["ai_output"],
        markdownOnly: true,
      },
    ];
    const sample57 = [
      "■ 正文前的装饰符号会被预设清理。",
      "<small>正文外的四个选项</small>",
      "<StatusBlock>",
      "<small>『22026-02-02 星期一 05:05 - 宗主府寝殿』",
      "■ 周围地点：内区长廊",
      "■ 叶婉君：正在门外候命</small>",
      "</StatusBlock>",
    ].join("\n");

    const oldBroken57 = tavernPipeline.prepareTavernCompatPageContent({
      rawSource: sample57,
      scripts: [...presetCleanupScripts57, cardStatusScript57],
      statData: null,
    });
    const newFixed57 = tavernPipeline.prepareTavernCompatPageContent({
      rawSource: sample57,
      scripts: [cardStatusScript57, ...presetCleanupScripts57],
      statData: null,
    });
    const oldHtml57 = [...oldBroken57.inlineWidgets, ...oldBroken57.statusWidgets][0]?.html || "";
    const newHtml57 = [...newFixed57.inlineWidgets, ...newFixed57.statusWidgets][0]?.html || "";
    assert.ok(
      !oldHtml57.includes("22026-02-02"),
      "Control check: preset-before-card wipes <small> inside <StatusBlock>",
    );
    assert.ok(
      newHtml57.includes("22026-02-02 星期一 05:05") &&
        newHtml57.includes("■ 周围地点：内区长廊") &&
        newHtml57.includes("■ 叶婉君：正在门外候命"),
      "Card-before-preset must preserve full <small> and ■ payload inside captured <StatusBlock> widget",
    );
    assert.ok(
      !newFixed57.prose.includes("■") && !newFixed57.prose.includes("正文外的四个选项"),
      "Preset cleanup regexes must still clean ■ and <small> in remaining prose outside protected widgets",
    );
  }

  // 58. Frontend Sparks (续写灵感) regressions: CoT-safe <options> extraction, reload precedence & composer draft replacement
  {
    const cotWithRealOptions58 = [
      "<think_nya>",
      "构思回复时参考示例：",
      "<options>",
      "1. 思考草稿里的假选项一",
      "2. 思考草稿里的假选项二",
      "</options>",
      "</think_nya>",
      "<game>窗外晨雾未散，她轻声推开了书房的门。</game>",
      "<options>",
      "1. 递上一杯温热的红茶",
      "2. 询问她昨夜留下的信件",
      "3. 陪她走到露台吹吹风",
      "</options>",
    ].join("\n");
    assert.deepEqual(
      rich.extractTheaterNativeSparks(cotWithRealOptions58),
      ["递上一杯温热的红茶", "询问她昨夜留下的信件", "陪她走到露台吹吹风"],
      "extractTheaterNativeSparks must ignore <options> inside <think_nya> and harvest only real outer <options>",
    );

    const cotOnlySamples58 = [
      "<think_nya><options>1. 仅在思考块内一\n2. 仅在思考块内二</options></think_nya>\n<game>正文没有选项。</game>",
      "<think><options>1. 假选项A\n2. 假选项B</options></think>\n正文内容",
      "<thought><options>1. 假选项A\n2. 假选项B</options></thought>\n正文内容",
      "<reasoning><options>1. 假选项A\n2. 假选项B</options></reasoning>\n正文内容",
      "<cot><options>1. 假选项A\n2. 假选项B</options></cot>\n正文内容",
      "<think_nya>未闭合的思考草稿 <options>1. 截断假选项一\n2. 截断假选项二</options>",
      "<thought><small>1️⃣ 思维链内小字选项一 2️⃣ 思维链内小字选项二</small></thought>\n正文内容",
    ];
    for (const sample of cotOnlySamples58) {
      assert.deepEqual(
        rich.extractTheaterNativeSparks(sample),
        [],
        `extractTheaterNativeSparks must return [] when sparks markup only appears inside thinking/CoT block: ${sample.slice(0, 48)}`,
      );
    }

    // Static invariant: clicking a spark in TheaterComposerToolbar replaces composer draft instead of appending
    assert.match(
      composerToolbarSrc,
      /displayedSparksList\.map\([\s\S]*?onRestoreComposerDraft\(\{\s*id:\s*Date\.now\(\),\s*text:\s*spark,\s*mode:\s*"replace",\s*\}\)/,
      "Clicking a spark in TheaterComposerToolbar must use mode: 'replace' instead of concatenating drafts",
    );

    // Static invariant: expanding a spark in TheaterWindow replaces composer draft instead of appending
    assert.match(
      windowSrc,
      /const handleExpandSpark = useCallback\([\s\S]*?setRestoreComposerDraft\(\{\s*id:\s*Date\.now\(\),\s*text:\s*res\.draft,\s*mode:\s*"replace"\s*\}\)/,
      "handleExpandSpark in TheaterWindow must use mode: 'replace' instead of appending onto previous draft",
    );

    // Static invariant: sparksSourceInfo prefers non-generic saved suggestedActions when distinct from nativeSparks
    assert.match(
      windowSrc,
      /const savedMatchesNative =[\s\S]*?if \(saved\.length > 0 && !isGeneric && \(normalizedNative\.length === 0 \|\| !savedMatchesNative\)\) \{\s*return \{\s*sparks: saved,\s*source: "saved",\s*modelUsed: null,\s*\};\s*\}\s*if \(normalizedNative\.length > 0\) \{\s*return \{ sparks: normalizedNative, source: "native", modelUsed: null \};/,
      "sparksSourceInfo must prefer user-regenerated non-generic suggestedActions over old nativeSparks on reload",
    );
  }

  // 59. Opening `/trigger` orphan-user routing & Floating Session-Script Overlay Host
  {
    const sessionHostSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterSessionScriptHost.tsx"),
      "utf8",
    );
    const htmlWidgetSrc = readFileSync(theaterHtmlWidgetPath, "utf8");
    const sandboxHostSrc = readSandboxHostBundleSrc();
    const turnRunnerSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterTurnRunner.ts"),
      "utf8",
    );

    // 59a. Pure `buildSessionOverlayClipPath` runtime tests
    const clipPathMatch = sessionHostSrc.match(
      /export function buildSessionOverlayClipPath\([\s\S]*?\n\}/,
    );
    assert.ok(clipPathMatch, "buildSessionOverlayClipPath must be exported from TheaterSessionScriptHost.tsx");
    const clipPathBundle = join(tempDir, "clipPathHelper.mjs");
    const clipPathJs = ts.transpileModule(
      `export type SandboxSessionOverlayState = { hasVisibleUi: boolean; fullViewport: boolean; dragging?: boolean; rects: Array<{ left: number; top: number; right: number; bottom: number }> };\n${clipPathMatch[0]}`,
      {
        compilerOptions: {
          module: ts.ModuleKind.ES2022,
          target: ts.ScriptTarget.ES2022,
        },
      },
    ).outputText;
    writeFileSync(clipPathBundle, clipPathJs, "utf8");
    const { buildSessionOverlayClipPath } = await import(pathToFileURL(clipPathBundle).href);
    assert.equal(
      buildSessionOverlayClipPath({ hasVisibleUi: false, fullViewport: false, rects: [] }, 1440, 900),
      "inset(100%)",
      "Hidden overlay must clip out 100% of viewport",
    );
    assert.equal(
      buildSessionOverlayClipPath({ hasVisibleUi: true, fullViewport: true, rects: [] }, 1440, 900),
      "none",
      "Full-viewport modal/backdrop overlay must clear clip-path",
    );
    assert.equal(
      buildSessionOverlayClipPath(
        { hasVisibleUi: true, fullViewport: false, dragging: true, rects: [{ left: 1360, top: 700, right: 1424, bottom: 764 }] },
        1440,
        900,
      ),
      "none",
      "Active pointer drag must temporarily clear clip-path so floating orbs drag smoothly",
    );
    assert.equal(
      buildSessionOverlayClipPath(
        { hasVisibleUi: true, fullViewport: false, rects: [{ left: 1360, top: 700, right: 1424, bottom: 764 }] },
        1440,
        900,
      ),
      "inset(700px 16px 136px 1360px round 16px)",
      "Single floating orb rect must generate tight inset(...) clip-path with pass-through outside",
    );
    assert.equal(
      buildSessionOverlayClipPath(
        {
          hasVisibleUi: true,
          fullViewport: false,
          rects: [
            { left: 16, top: 400, right: 52, bottom: 520 },
            { left: 1360, top: 700, right: 1424, bottom: 764 },
          ],
        },
        1440,
        900,
      ),
      'path(evenodd, "M 16,400 H 52 V 520 H 16 Z M 1360,700 H 1424 V 764 H 1360 Z")',
      "Multiple floating widgets must generate multi-rect path(evenodd, ...) clip-path",
    );

    // 59b. Wiring invariants for `/trigger` orphan-user targeting & floating overlay host
    assert.match(
      htmlWidgetSrc,
      /effects\.triggerRequested[\s\S]*?cbs\.onTriggerContinue\?\.\(effects\.session\)/,
      "TheaterHtmlWidget must forward effects.session into onTriggerContinue on /trigger",
    );
    assert.match(
      windowSrc,
      /handleWidgetTriggerContinueStable[\s\S]*?resolveActiveLeafStoryNode\(effectiveSession\)/,
      "TheaterWindow must target the active leaf node (including orphan_user nodes) on widget /trigger",
    );
    assert.match(
      turnRunnerSrc,
      /const isOrphanUserLeaf = \(targetStoryNode\.stageTurn\.beats\?\.length \?\? 0\) === 0;[\s\S]*?setPendingNewPage\(isOrphanUserLeaf\)/,
      "useTheaterTurnRunner must transition cleanly to a new streaming page when continuing an orphan_user leaf",
    );
    assert.match(
      sandboxHostSrc,
      /type:\s*"elaina_session_overlay_state"/,
      "Sandbox/host.ts must emit elaina_session_overlay_state for floating session script UIs",
    );
    assert.match(
      sessionHostSrc,
      /createPortal\([\s\S]*?data-testid="theater-session-script-overlay"[\s\S]*?viewportOverlayMode/,
      "TheaterSessionScriptHost must mount its persistent iframe in an in-stage portal with viewportOverlayMode",
    );
    assert.match(
      sandboxHostSrc,
      /document\.documentElement\.children[\s\S]*?child === document\.head \|\| child === document\.body/,
      "Sandbox/host.ts overlay scanner must also inspect floating overlays mounted directly on document.documentElement",
    );
    const wideModalSrc = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterWideStatusModal.tsx"),
      "utf8",
    );
    assert.match(
      wideModalSrc,
      /max-h-\[92vh\][\s\S]*?isDarkModalSurface/,
      "TheaterWideStatusModal must use adaptive max-h-[92vh] height and stage-theme-aware light/dark surface",
    );
  }

  // 60. Track 11: Bounded bold whitespace tolerance, Grimoire foldout safe Markdown, & toolbar layout/icon parity
  {
    const displayRegexMod60 = await import(
      `${pathToFileURL(join(tempDir, "theaterDisplayRegex.mjs")).href}?t=${Date.now()}`
    );

    // 60a. Light-HTML bounded bold whitespace tolerance (stray inner spaces vs math/code preservation)
    const strayBoldHtml = displayRegexMod60.normalizeStaticLightHtmlFragment(
      '<details><summary>记录</summary>\n\n### ** `哼，不过是区区门外老仆的敲门罢了，本宫岂会乱了阵脚`**\n\n### **`哼，区区荒唐透顶的惩罚条例，岂能吓住本宫半步`**\n\n** 标题** 与 **标题 ** 与 ** `双侧空格` ** 与 ** 中文双侧 **\n\n2 ** 3 ** 4 和 a ** b ** c 和 `** 代码内不改 **`\n</details>',
    );
    assert.ok(
      strayBoldHtml.includes(
        '<h3 class="elaina-md-heading elaina-md-h3"><strong><code class="elaina-md-inline-code">哼，不过是区区门外老仆的敲门罢了，本宫岂会乱了阵脚</code></strong></h3>',
      ),
      `Asymmetric stray bold space before inline code must render cleanly, got:\n${strayBoldHtml}`,
    );
    assert.ok(
      strayBoldHtml.includes(
        '<h3 class="elaina-md-heading elaina-md-h3"><strong><code class="elaina-md-inline-code">哼，区区荒唐透顶的惩罚条例，岂能吓住本宫半步</code></strong></h3>',
      ),
      `Valid bold around inline code must render cleanly, got:\n${strayBoldHtml}`,
    );
    assert.ok(
      strayBoldHtml.includes("<strong>标题</strong>") &&
        strayBoldHtml.includes('<strong><code class="elaina-md-inline-code">双侧空格</code></strong>') &&
        strayBoldHtml.includes("<strong>中文双侧</strong>"),
      `Bounded inner bold spaces must normalize cleanly, got:\n${strayBoldHtml}`,
    );
    assert.ok(
      strayBoldHtml.includes("2 ** 3 ** 4") &&
        strayBoldHtml.includes("a ** b ** c") &&
        strayBoldHtml.includes('<code class="elaina-md-inline-code">** 代码内不改 **</code>'),
      `Math exponentiation and inline code must stay untouched, got:\n${strayBoldHtml}`,
    );

    // 60b. RichText bounded bold whitespace tolerance
    const richStrayRuns = rich.parseTheaterInlineRuns(
      "** `哼，不过是区区门外老仆的敲门罢了`** 与 ** 标题** 与 2 ** 3 ** 4 与 a ** b ** c",
    );
    const richJoined = richStrayRuns.map((r) => r.text).join("");
    assert.ok(
      !richStrayRuns.some((r) => r.text.includes("哼") && !r.bold),
      `parseTheaterInlineRuns must render ** \`...\`** as bold, got: ${JSON.stringify(richStrayRuns)}`,
    );
    assert.ok(
      richJoined.includes("2 ** 3 ** 4") && richJoined.includes("a ** b ** c"),
      `parseTheaterInlineRuns must preserve math exponentiation, got: ${richJoined}`,
    );

    // 60c. Parchment (`书卷`) foldout safe Markdown renderer + XSS neutralization
    const foldHtml = displayRegexMod60.renderFoldoutMarkdownToSafeHtml(
      '---\n### ** `内心独白`**\n- **状态:** `冷静`\n> 窗外雨声渐密\n<script>alert(1)</script><img src=x onerror="alert(2)">',
    );
    assert.ok(foldHtml.includes('<hr class="elaina-md-hr" />'), foldHtml);
    assert.ok(
      foldHtml.includes(
        '<h3 class="elaina-md-heading elaina-md-h3"><strong><code class="elaina-md-inline-code">内心独白</code></strong></h3>',
      ),
      foldHtml,
    );
    assert.ok(
      foldHtml.includes(
        '<ul class="elaina-md-list"><li><strong>状态:</strong> <code class="elaina-md-inline-code">冷静</code></li></ul>',
      ),
      foldHtml,
    );
    assert.ok(foldHtml.includes('<blockquote class="elaina-md-blockquote">窗外雨声渐密</blockquote>'), foldHtml);
    assert.ok(
      !foldHtml.includes("<script>") &&
        !foldHtml.includes("<img") &&
        foldHtml.includes("&lt;script&gt;alert(1)&lt;/script&gt;"),
      `renderFoldoutMarkdownToSafeHtml must neutralize raw HTML/script tags, got:\n${foldHtml}`,
    );

    // 60d. Composer toolbar wrap & footer overlap guard
    const toolbarSrc60 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterComposerToolbar.tsx"),
      "utf8",
    );
    const composerSrc60 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterQuillComposer.tsx"),
      "utf8",
    );
    assert.ok(
      !toolbarSrc60.includes("sm:flex-nowrap"),
      "TheaterComposerToolbar must not use rigid sm:flex-nowrap that overflows narrow book layouts",
    );
    assert.match(
      composerSrc60,
      /flex flex-wrap items-center justify-between gap-x-2 gap-y-1|flex-wrap items-center justify-between gap-x-2 gap-y-1/,
      "TheaterQuillComposer footer row must allow flex-wrap with gap-y-1 to prevent left/right overlap",
    );
  }

  // 61. Dual-Track Convergence Parity Assertions (Tracks F1/F2/C1/C2/C3/C4)
  {
    // 61a. Runtime parity: normalizePlainProseAtxHeadings (#..######, no **** double-wrap, fenced code preserved)
    const displayRegexMod61 = await import(
      `${pathToFileURL(join(tempDir, "theaterDisplayRegex.mjs")).href}?v61=${Date.now()}`
    );
    const atxSample = [
      "# 一级标题",
      "## 二级标题",
      "### **三级加粗标题**",
      "#### 四级标题",
      "##### 五级小节",
      "###### 六级注记",
      "```markdown",
      "### 代码块内原样保留",
      "###### 也原样保留",
      "```",
    ].join("\n");
    const normalizedAtx = displayRegexMod61.normalizePlainProseAtxHeadings(atxSample);
    assert.ok(
      normalizedAtx.includes("**一级标题**") &&
        normalizedAtx.includes("**二级标题**") &&
        normalizedAtx.includes("**三级加粗标题**") &&
        normalizedAtx.includes("**四级标题**") &&
        normalizedAtx.includes("**五级小节**") &&
        normalizedAtx.includes("**六级注记**"),
      `normalizePlainProseAtxHeadings must convert #..###### headings cleanly, got:\n${normalizedAtx}`,
    );
    assert.ok(
      !normalizedAtx.includes("****"),
      `normalizePlainProseAtxHeadings must NEVER double-wrap ### **标题** into ****标题****, got:\n${normalizedAtx}`,
    );
    assert.ok(
      normalizedAtx.includes("### 代码块内原样保留") &&
        normalizedAtx.includes("###### 也原样保留"),
      `normalizePlainProseAtxHeadings must preserve fenced code blocks verbatim, got:\n${normalizedAtx}`,
    );

    // 61b. Runtime parity: buildSharedMarkdownCss (shadow + main emit matching .elaina-md-* selectors & metrics)
    const sharedMdMod61 = await import(
      `${pathToFileURL(join(tempDir, "sharedMarkdownCss.mjs")).href}?v61=${Date.now()}`
    );
    const shadowLightCss = sharedMdMod61.buildSharedMarkdownCss(":host", "shadow", { isDark: false });
    const shadowDarkCss = sharedMdMod61.buildSharedMarkdownCss(":host", "shadow", { isDark: true });
    const mainCss = sharedMdMod61.buildSharedMarkdownCss(".theater-grimoire-foldout-md", "main");
    for (const [label, css] of [
      ["shadow-light", shadowLightCss],
      ["shadow-dark", shadowDarkCss],
      ["main", mainCss],
    ]) {
      for (const sel of [
        ".elaina-md-h1 { font-size: 1.22em; }",
        ".elaina-md-h2 { font-size: 1.14em; }",
        ".elaina-md-h3 { font-size: 1.08em; }",
        ".elaina-md-h4 { font-size: 1.02em; }",
        ".elaina-md-h5 { font-size: 0.96em;",
        ".elaina-md-h6 { font-size: 0.92em;",
        ".elaina-md-blockquote",
        "border-left: 3px solid",
        ".elaina-md-code",
        "pre.elaina-md-codeblock",
      ]) {
        assert.ok(
          css.includes(sel),
          `buildSharedMarkdownCss (${label}) missing canonical rule/metric: ${sel}`,
        );
      }
    }
    assert.ok(
      shadowLightCss.includes("--SmartThemeBodyColor") &&
        shadowDarkCss.includes("--SmartThemeBodyColor") &&
        mainCss.includes("--th-ink-primary") &&
        mainCss.includes("--th-font-mono"),
      "buildSharedMarkdownCss must bind --SmartTheme* in shadow mode and --th-* in main mode",
    );

    // 61c. Source invariants: unified toolbar pills/popovers, ReaderBar dark surface, ChapterBar CAPUT guard
    const toolbarSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterComposerToolbar.tsx"),
      "utf8",
    );
    assert.match(toolbarSrc61, /<TheaterActionPill\b/);
    assert.match(toolbarSrc61, /<TheaterPopoverSurface\b/);
    assert.ok(
      !/isModernTavernSurface\s*\?\s*\(\s*<button\b/.test(toolbarSrc61),
      "TheaterComposerToolbar must have 0 remaining `isModernTavernSurface ? (<button ...)` raw pill forks",
    );

    const readerBarSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterReaderBar.tsx"),
      "utf8",
    );
    assert.match(
      readerBarSrc61,
      /\bconst\s+isDark\s*=\s*isDarkResolvedSurface\s*;/,
      "TheaterReaderBar must bind `const isDark = isDarkResolvedSurface;` so grimoire + nocturne renders dark",
    );

    const chapterBarSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterChapterBar.tsx"),
      "utf8",
    );
    assert.match(
      chapterBarSrc61,
      /isZeroChromeCanvas\s*\|\|\s*isModernTavernSurface/,
      "TheaterChapterBar must guard CAPUT label with `isZeroChromeCanvas || isModernTavernSurface`",
    );

    // 61d. Source invariants: in-stage portal root, getTheaterPortalContainer(), & canonical --th-z-* ladder
    const windowSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterWindow.tsx"),
      "utf8",
    );
    const scriptHostSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterSessionScriptHost.tsx"),
      "utf8",
    );
    const bioModalSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterCardBioModal.tsx"),
      "utf8",
    );
    const styledRunSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterStyledRun.tsx"),
      "utf8",
    );
    const collapsibleSheetSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterCollapsibleSheet.tsx"),
      "utf8",
    );
    const confirmDialogSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "overlays", "TheaterConfirmDialogHost.tsx"),
      "utf8",
    );
    const interactionOverlaysSrc61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterInteractionOverlays.tsx"),
      "utf8",
    );
    const tokensCss61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "theaterTokens.css"),
      "utf8",
    );
    const folioCss61 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterFolio.css"),
      "utf8",
    );

    assert.match(
      windowSrc61,
      /data-theater-portal-root=""/,
      "TheaterWindow must mount in-stage [data-theater-portal-root] container",
    );
    for (const [name, src] of [
      ["TheaterSessionScriptHost.tsx", scriptHostSrc61],
      ["overlays/TheaterCardBioModal.tsx", bioModalSrc61],
      ["TheaterStyledRun.tsx", styledRunSrc61],
      ["TheaterCollapsibleSheet.tsx", collapsibleSheetSrc61],
      ["TheaterChapterBar.tsx", chapterBarSrc61],
    ]) {
      assert.match(
        src,
        /getTheaterPortalContainer\(\)/,
        `${name} must portal overlays via getTheaterPortalContainer()`,
      );
    }

    // Verify canonical --th-z-* ladder definitions and strict monotonic order:
    // confirm(120) > toast(105) > contextmenu(100) > lightbox(95) > gloss(85) > modal(80) > popover(60) > drawer(45) > dock(35)
    const parseZToken = (tokenName) => {
      const m = tokensCss61.match(new RegExp(`--th-z-${tokenName}:\\s*(\\d+)\\s*;`));
      assert.ok(m, `theaterTokens.css missing --th-z-${tokenName}`);
      return Number(m[1]);
    };
    const zConfirm = parseZToken("confirm");
    const zToast = parseZToken("toast");
    const zContextMenu = parseZToken("contextmenu");
    const zLightbox = parseZToken("lightbox");
    const zGloss = parseZToken("gloss");
    const zModal = parseZToken("modal");
    const zPopover = parseZToken("popover");
    const zDrawer = parseZToken("drawer");
    const zDock = parseZToken("dock");
    assert.deepEqual(
      [zConfirm, zToast, zContextMenu, zLightbox, zGloss, zModal, zPopover, zDrawer, zDock],
      [120, 105, 100, 95, 85, 80, 60, 45, 35],
      "theaterTokens.css --th-z-* ladder must match canonical 120 > 105 > 100 > 95 > 85 > 80 > 60 > 45 > 35 values",
    );
    assert.match(confirmDialogSrc61, /z-\[var\(--th-z-confirm,120\)\]/);
    assert.match(windowSrc61, /z-\[var\(--th-z-toast,105\)\]/);
    assert.match(interactionOverlaysSrc61, /z-\[var\(--th-z-contextmenu,100\)\]/);
    assert.match(styledRunSrc61, /z-\[var\(--th-z-gloss,85\)\]/);
    assert.match(bioModalSrc61, /z-\[var\(--th-z-modal,80\)\]/);
    assert.match(collapsibleSheetSrc61, /z-\[var\(--th-z-modal,80\)\]/);
    assert.match(chapterBarSrc61, /z-\[var\(--th-z-popover,60\)\]/);
    assert.match(scriptHostSrc61, /z-\[var\(--th-z-drawer,45\)\]/);
    assert.match(folioCss61, /z-index:\s*var\(--th-z-dock,\s*35\)/);
  }

  // 62. StageDog / JS-Slash-Runner Session-Script Host Compatibility Fixes
  {
    const bridgeSrc62 = readFileSync(join(webRoot, "src", "Sandbox", "tavernBridge.ts"), "utf8");
    const sessionHostSrc62 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterSessionScriptHost.tsx"),
      "utf8",
    );

    // 62.1 Hidden World Info UI stub in buildSessionScriptHostHtml (without violating Bundle W's zero raw <select> JSX rule)
    assert.match(
      sessionHostSrc62,
      /<div id="elaina-st-wi-stub" style="display:none" aria-hidden="true"><div id="wiActivationSettings"><\/div><\/div>[\s\S]*?createElement\("select"\)[\s\S]*?sel\.id = "world_info_sort_order"[\s\S]*?opt13\.value = "13"[\s\S]*?opt13\.selected = true;/,
      "buildSessionScriptHostHtml must mount hidden #world_info_sort_order (options 0 & 13) and #wiActivationSettings stubs before session scripts",
    );

    // 62.2 replaceScriptInfo + per-script string getScriptInfo across tavernBridge & TheaterSessionScriptHost
    assert.match(
      bridgeSrc62,
      /const scriptInfoById = new Map<string, string>\(\);/,
      "tavernBridge must track per-script info strings in scriptInfoById",
    );
    assert.match(
      bridgeSrc62,
      /const getScriptInfo = \(scriptId\?: string\): string =>/,
      "tavernBridge getScriptInfo must return a string (with optional explicit scriptId)",
    );
    assert.match(
      bridgeSrc62,
      /const replaceScriptInfo = \(\.\.\.args: unknown\[\]\): void =>/,
      "tavernBridge must define replaceScriptInfo supporting 1-arg and 2-arg overloads",
    );
    assert.match(
      bridgeSrc62,
      /replaceScriptInfo: scopedReplaceScriptInfo,/,
      "createScopedScriptBridge must expose scoped replaceScriptInfo",
    );
    assert.match(
      bridgeSrc62,
      /win\.replaceScriptInfo = replaceScriptInfo;/,
      "tavernBridge must expose win.replaceScriptInfo globally",
    );
    assert.match(
      bridgeSrc62,
      /win\.__elainaSeedScriptInfo = seedScriptInfoFor;/,
      "tavernBridge must expose win.__elainaSeedScriptInfo for script info seeding",
    );
    const replaceScriptInfoBindings = sessionHostSrc62.match(
      /var replaceScriptInfo = __scoped \? __scoped\.replaceScriptInfo : window\.replaceScriptInfo;/g,
    );
    assert.equal(
      replaceScriptInfoBindings?.length,
      2,
      "TheaterSessionScriptHost must bind scoped replaceScriptInfo in both session-script and host-status wrappers",
    );

    // 62.3 1-arg & 2-arg (scriptId, ...) overloads on Script Buttons APIs
    assert.match(
      bridgeSrc62,
      /const resolveScriptTarget = \([\s\S]*?args\.length >= 2 && typeof args\[0\] === "string"/,
      "tavernBridge must support 1-arg and 2-arg (scriptId, ...) overloads via resolveScriptTarget",
    );
    assert.match(
      bridgeSrc62,
      /const appendInexistentScriptButtons = \(\.\.\.args: unknown\[\]\) => \{[\s\S]*?resolveScriptTarget\(/,
      "appendInexistentScriptButtons must support both (buttons) and (scriptId, buttons)",
    );
    assert.match(
      bridgeSrc62,
      /const scopedAppendInexistentScriptButtons = \(\.\.\.args: unknown\[\]\) => \{[\s\S]*?resolveScriptTarget\(sid, sname, args\)/,
      "scopedAppendInexistentScriptButtons must support both (buttons) and (scriptId, buttons)",
    );
    assert.match(
      bridgeSrc62,
      /const scopedReplaceScriptButtons = \(\.\.\.args: unknown\[\]\) => \{[\s\S]*?resolveScriptTarget\(sid, sname, args\)/,
      "scopedReplaceScriptButtons must support both (buttons) and (scriptId, buttons)",
    );
    assert.match(
      bridgeSrc62,
      /const scopedUpdateScriptButtonsWith = \(\.\.\.args: unknown\[\]\) => \{[\s\S]*?resolveScriptTarget\(sid, sname, args\)/,
      "scopedUpdateScriptButtonsWith must support both (updater) and (scriptId, updater)",
    );

    // 62.4 updateLorebookEntriesWith alias -> updateWorldbookWith
    assert.match(
      bridgeSrc62,
      /updateLorebookEntriesWith: updateWorldbookWith,/,
      "rawTavernHelper must expose updateLorebookEntriesWith alias to updateWorldbookWith",
    );
    assert.match(
      bridgeSrc62,
      /win\.updateLorebookEntriesWith = updateWorldbookWith;/,
      "tavernBridge must expose win.updateLorebookEntriesWith alias globally",
    );

    // 62.5 Default SillyTavern.extensionSettings.character_allowed_regex = []
    assert.match(
      bridgeSrc62,
      /const ensureDefaultExtensionSettings = \(\) => \{\s*if \(!Array\.isArray\(extensionSettingsCache\.character_allowed_regex\)\) \{\s*extensionSettingsCache\.character_allowed_regex = \[\];\s*\}/,
      "ensureDefaultExtensionSettings must default extensionSettingsCache.character_allowed_regex to [] before early returns",
    );
  }

  // 63. Track 12: Sandbox Synchronous Dynamic Image Proxy & Disk Cache Enforcement
  {
    const proxyRouterPath63 = join(webRoot, "src", "Sandbox", "proxyRouter.ts");
    const proxyRouterSrc63 = readFileSync(proxyRouterPath63, "utf8");
    const hostSrc63 = readFileSync(join(webRoot, "src", "Sandbox", "host.ts"), "utf8");

    // 63.1 Synchronous interceptors in proxyRouter.ts
    assert.match(
      proxyRouterSrc63,
      /export function rewriteHtmlStringMediaUrls\(/,
      "proxyRouter must export rewriteHtmlStringMediaUrls helper",
    );
    assert.match(
      proxyRouterSrc63,
      /document\.createElement\("template"\)/,
      "rewriteHtmlStringMediaUrls must parse via inert <template> (zero network/script side effects)",
    );
    assert.match(
      proxyRouterSrc63,
      /tag === "SCRIPT" \|\|\s*tag === "STYLE" \|\|\s*tag === "TEXTAREA" \|\|\s*tag === "TITLE" \|\|\s*tag === "TEMPLATE"/,
      "shouldSkipHtmlMediaRewriteTarget must skip SCRIPT, STYLE, TEXTAREA, TITLE, and TEMPLATE",
    );
    assert.match(
      proxyRouterSrc63,
      /Object\.defineProperty\(HTMLImageElement\.prototype,\s*"src"/,
      "proxyRouter must patch HTMLImageElement.prototype.src setter",
    );
    assert.match(
      proxyRouterSrc63,
      /Element\.prototype\.setAttribute = function patchedSetAttribute\(/,
      "proxyRouter must patch Element.prototype.setAttribute for media src and inline style url()",
    );
    assert.match(
      proxyRouterSrc63,
      /Object\.defineProperty\(innerHtmlOwner,\s*"innerHTML"/,
      "proxyRouter must patch Element.prototype.innerHTML setter",
    );
    assert.match(
      proxyRouterSrc63,
      /Element\.prototype\.insertAdjacentHTML = function patchedInsertAdjacentHTML\(/,
      "proxyRouter must patch Element.prototype.insertAdjacentHTML",
    );

    // 63.2 Runtime idempotency checks on rewriteSandboxResourceUrl & rewriteCssUrls
    const proxyRouterTranspiled63 = ts.transpileModule(proxyRouterSrc63, {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
        importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
      },
    }).outputText;
    const outProxyRouterPath63 = join(tempDir, "proxyRouter63.mjs");
    writeFileSync(outProxyRouterPath63, proxyRouterTranspiled63, "utf8");
    const proxyMod63 = await import(`${pathToFileURL(outProxyRouterPath63).href}?v63=${Date.now()}`);
    const enabledCfg = { proxyAvailable: true, vendorBasePath: "/vendor", localGallery: null };
    const disabledCfg = { proxyAvailable: false, vendorBasePath: "/vendor", localGallery: null };
    const rawGitImg = "https://raw.githubusercontent.com/org/repo/main/gu_haitang_naked.png";
    const proxiedRes = proxyMod63.rewriteSandboxResourceUrl(rawGitImg, enabledCfg);
    assert.equal(proxiedRes.proxied, true, "external raw.githubusercontent.com image must be routed through /proxy");
    assert.equal(proxiedRes.url, `/proxy?url=${encodeURIComponent(rawGitImg)}`);
    // Idempotency: /proxy?, /gallery?, data:, blob: must NEVER be double-proxied
    for (const safeUrl of [
      proxiedRes.url,
      "/gallery?card=c1&path=a.png",
      "data:image/png;base64,AAAA",
      "blob:http://elaina-sandbox.localhost/1234",
    ]) {
      const again = proxyMod63.rewriteSandboxResourceUrl(safeUrl, enabledCfg);
      assert.equal(again.proxied, false, `must not double-proxy ${safeUrl}`);
      assert.equal(again.url, safeUrl, `must preserve ${safeUrl} verbatim`);
    }
    // Proxy-disabled short-circuit
    assert.equal(
      proxyMod63.rewriteHtmlStringMediaUrls(`<img src="${rawGitImg}">`, disabledCfg),
      `<img src="${rawGitImg}">`,
      "rewriteHtmlStringMediaUrls must short-circuit when proxyAvailable is false",
    );
    // CSS url(...) idempotency & rewrite
    const cssRewritten = proxyMod63.rewriteCssUrls(`background-image: url("${rawGitImg}")`, enabledCfg);
    assert.ok(cssRewritten.includes(`/proxy?url=${encodeURIComponent(rawGitImg)}`), "rewriteCssUrls must proxy external url()");
    assert.equal(
      proxyMod63.rewriteCssUrls(cssRewritten, enabledCfg),
      cssRewritten,
      "rewriteCssUrls must be idempotent on already-proxied URLs",
    );

    // 63.3 Post-script rescan, eager loading, author-hide recovery & load reportHeight in host.ts
    assert.match(
      hostSrc63,
      /window\.dispatchEvent\(new Event\("load"\)\);[\s\S]*?scanSandboxMediaSubtree\(targetEl, proxyConfig, baseUrl, diagnostics, rpc\);/,
      "mountHtmlFragmentInto must rescan targetEl after inline scripts and DOMContentLoaded/load dispatch",
    );
    assert.match(
      hostSrc63,
      /const postMountRoot = getLiveMountRoot\(\);\s*if \(postMountRoot\) \{\s*(?:\/\/[^\n]*\n\s*)*scanSandboxMediaSubtree\(postMountRoot, activeProxyConfig, undefined, diagnostics, rpc\);/,
      "host.ts must unconditionally rescan postMountRoot after initial scripts and microtasks",
    );
    assert.match(
      hostSrc63,
      /img\.addEventListener\("load",\s*\(\)\s*=>\s*\{[\s\S]*?elainaRecoveringAuthorHide[\s\S]*?reportHeight\(rpc\);/,
      "bindSandboxImageElement load handler must restore author-hidden fallback siblings and call reportHeight(rpc)",
    );
  }

  // 64. Track 13: /ruby Slash RPC Bridge & Clean Zero-Error Empty-Render Widget Handling
  {
    const bridgePath64 = join(webRoot, "src", "Sandbox", "tavernBridge.ts");
    const bridgeSrc64 = readFileSync(bridgePath64, "utf8");
    const widgetSrc64 = readFileSync(theaterHtmlWidgetPath, "utf8");
    const apiBundleSrc64 = readTheaterApiBundleSrc();

    // 64.1 Executable /ruby slash command parser tests
    writeFileSync(
      join(tempDir, "diagnostics64.mjs"),
      "export function wrapApiWithDiagnostics(x) { return x; }\n",
      "utf8",
    );
    writeFileSync(
      join(tempDir, "ejsRuntime64.mjs"),
      "export function createEjsTemplateRuntime() { return {}; }\n",
      "utf8",
    );
    writeFileSync(
      join(tempDir, "types64.mjs"),
      'export const SANDBOX_CHANNEL = "elaina_sandbox_v1";\n',
      "utf8",
    );
    writeFileSync(
      join(tempDir, "zodShim64.mjs"),
      "export function createZodShim() { return {}; }\n",
      "utf8",
    );
    const bridgeTranspiled64 = ts.transpileModule(bridgeSrc64, {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
        importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
      },
    }).outputText
      .replaceAll('from "./diagnostics"', 'from "./diagnostics64.mjs"')
      .replaceAll('from "./ejsRuntime"', 'from "./ejsRuntime64.mjs"')
      .replaceAll('from "./types"', 'from "./types64.mjs"')
      .replaceAll('from "./zodShim"', 'from "./zodShim64.mjs"');
    const outBridgePath64 = join(tempDir, "tavernBridge64.mjs");
    writeFileSync(outBridgePath64, bridgeTranspiled64, "utf8");
    const bridgeMod64 = await import(`${pathToFileURL(outBridgePath64).href}?v64=${Date.now()}`);
    assert.equal(typeof bridgeMod64.parseRubySlashCommand, "function", "tavernBridge must export parseRubySlashCommand");

    assert.deepEqual(
      bridgeMod64.parseRubySlashCommand('/ruby key="海棠_改造状态" json=true read'),
      { mode: "read", key: "海棠_改造状态", json: true },
      "parseRubySlashCommand must parse quoted key + json=true + read",
    );
    assert.deepEqual(
      bridgeMod64.parseRubySlashCommand('/ruby task="海棠的【身体改造状态分析】" json=true run'),
      { mode: "run", task: "海棠的【身体改造状态分析】", json: true },
      "parseRubySlashCommand must parse quoted task + json=true + run",
    );
    assert.deepEqual(
      bridgeMod64.parseRubySlashCommand("/ruby task='性奴从属' json=true run"),
      { mode: "run", task: "性奴从属", json: true },
      "parseRubySlashCommand must parse single-quoted task + json=true + run",
    );
    assert.deepEqual(
      bridgeMod64.parseRubySlashCommand("/ruby key=foo read"),
      { mode: "read", key: "foo", json: false },
      "parseRubySlashCommand must parse unquoted key + read with json=false default",
    );
    assert.deepEqual(
      bridgeMod64.parseRubySlashCommand("/ruby task=bar json=false run"),
      { mode: "run", task: "bar", json: false },
      "parseRubySlashCommand must parse unquoted task + json=false + run",
    );
    assert.equal(
      bridgeMod64.parseRubySlashCommand("/echo hello"),
      null,
      "parseRubySlashCommand must ignore non-/ruby slash commands",
    );
    assert.equal(
      bridgeMod64.parseRubySlashCommand("/ruby"),
      null,
      "parseRubySlashCommand must return null for bare /ruby without arguments",
    );

    // 64.2 Correlated /ruby RPC bridge & host wiring
    assert.match(
      bridgeSrc64,
      /type:\s*"elaina_th_ruby_command"/,
      "tavernBridge must post elaina_th_ruby_command RPC messages",
    );
    assert.match(
      bridgeSrc64,
      /data\.type !== "elaina_th_ruby_result"/,
      "tavernBridge must listen for elaina_th_ruby_result responses",
    );
    assert.match(
      bridgeSrc64,
      /const rubyParsed = parseRubySlashCommand\(trimmed\);\s*if \(rubyParsed\) \{\s*return executeRubySlashCommand\(rubyParsed\);/,
      "tavernBridge triggerSlash must route /ruby commands through executeRubySlashCommand",
    );
    assert.match(
      apiBundleSrc64,
      /\brubyRead\s*(?::\s*(?:async\s*)?)?\(/,
      "theaterApi must expose rubyRead",
    );
    assert.match(
      apiBundleSrc64,
      /\brubyRun\s*(?::\s*(?:async\s*)?)?\(/,
      "theaterApi must expose rubyRun",
    );
    assert.match(
      widgetSrc64,
      /rawData\.type === "elaina_th_ruby_command"[\s\S]*?instanceId === instanceId/,
      "TheaterHtmlWidget must handle origin-pinned elaina_th_ruby_command RPCs",
    );
    assert.match(
      widgetSrc64,
      /type:\s*"elaina_th_ruby_result"/,
      "TheaterHtmlWidget must reply with elaina_th_ruby_result",
    );
    assert.match(
      widgetSrc64,
      /theaterApi\s*\.\s*rubyRead\(/,
      "TheaterHtmlWidget must invoke theaterApi.rubyRead for /ruby read",
    );
    assert.match(
      widgetSrc64,
      /theaterApi\s*\.\s*rubyRun\([\s\S]*?onSessionUpdated\(res\.session\)/,
      "TheaterHtmlWidget must invoke theaterApi.rubyRun and refresh session store when session is returned",
    );

    // 64.3 Clean zero-error conditional empty-render handling (non-alarm) vs hard circuit breaker
    assert.match(
      widgetSrc64,
      /const isCleanEmptyRender = Boolean\([\s\S]*?health\.phase === "settled"[\s\S]*?health\.emptyRender[\s\S]*?health\.scriptErrorCount === 0[\s\S]*?health\.missingApiCount === 0[\s\S]*?health\.failedUrlCount === 0/,
      "TheaterHtmlWidget must isolate clean zero-error empty renders from fatal circuit-breaker errors",
    );
    assert.match(
      widgetSrc64,
      /data-testid="theater-widget-clean-empty"[\s\S]*?当前幕无匹配展示内容[\s\S]*?重新挂载/,
      "TheaterHtmlWidget must render quiet muted clean-empty bar with remount action",
    );
    assert.match(
      widgetSrc64,
      /if \(health\.scriptErrorCount > 0\)[\s\S]*?if \(health\.missingApiCount > 0\)[\s\S]*?if \(health\.failedUrlCount > 0\)/,
      "TheaterHtmlWidget must preserve hard circuit-breaker banner for real script/API/network failures",
    );
    assert.doesNotMatch(
      widgetSrc64,
      /组件挂载后未渲染出可见内容（可能是纯占位脚本或受限宿主组件）/,
      "TheaterHtmlWidget must not trip the scary circuit-breaker banner on clean zero-error empty renders",
    );
  }

  // 65. Track 16B: Multi-Role Status+Inline Slot Promotion, Status Chrome Suppression &
  // Pure-Display Dialogue Bubble / Anchor `<details>` Guard (100% card-agnostic)
  {
    const hostMountRouterPath65 = join(
      webRoot,
      "src",
      "UI",
      "Theater",
      "renderers",
      "hostMountRouter.ts",
    );
    const hostMountRouterSrc65 = readFileSync(hostMountRouterPath65, "utf8");
    const tavernCompatSrc65 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "renderers", "TavernCompatRenderer.tsx"),
      "utf8",
    );

    writeFileSync(
      join(tempDir, "sessionScriptHostStub65.mjs"),
      [
        'export function buildSafeDynamicImportBootstrapScript() { return ""; }',
        "export function transformSessionScriptForScopedAsync(code) { return code; }",
      ].join("\n"),
      "utf8",
    );
    const hostMountTranspiled65 = ts.transpileModule(hostMountRouterSrc65, {
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
        importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
      },
    }).outputText
      .replaceAll('from "../TheaterSessionScriptHost"', 'from "./sessionScriptHostStub65.mjs"')
      .replaceAll('from "./theaterDisplayRegex"', 'from "./theaterDisplayRegex.mjs"');
    const outHostMountPath65 = join(tempDir, "hostMountRouter65.mjs");
    writeFileSync(outHostMountPath65, hostMountTranspiled65, "utf8");
    const hostMountMod65 = await import(
      `${pathToFileURL(outHostMountPath65).href}?v65=${Date.now()}`
    );

    const multiRoleScript65 = {
      id: "multi_role_engine_65",
      name: "Multi-Role Status + Inline Engine",
      enabled: true,
      content: `
        function mountStatusBar(mesText) {
          const ribbon = document.createElement("div");
          ribbon.id = "demo-status-ribbon";
          ribbon.innerHTML = "<button>Status</button>";
          ribbon.addEventListener("click", () => {});
          mesText.appendChild(ribbon);
        }
        function hydrateCards(root) {
          for (const box of root.querySelectorAll(".demo-card-box, [data-demo-mount='inline']")) {
            const btn = document.createElement("button");
            btn.addEventListener("click", () => {});
            box.appendChild(btn);
          }
          for (const dlg of root.querySelectorAll(".demo-dlg, .la-dlg-card")) {
            const sp = dlg.getAttribute("data-la-speaker") || dlg.getAttribute("data-demo");
            dlg.setAttribute("data-styled", sp || "1");
          }
        }
        function attachAboveAnchor(text) {
          const holder = document.createElement("div");
          holder.innerHTML = "bar";
          const first = text.querySelector("details.demo-fold");
          if (first) text.insertBefore(holder, first);
        }
      `,
    };

    const interactiveDetailsScript65 = {
      id: "interactive_details_engine_65",
      name: "Interactive Details Engine",
      enabled: true,
      content: `
        function hydrateSecretDetails(root) {
          for (const det of root.querySelectorAll("details.demo-secret-card")) {
            if (det.classList.contains("demo-secret-card")) {
              const btn = document.createElement("button");
              btn.addEventListener("click", () => { det.innerHTML = "unlocked"; });
              det.appendChild(btn);
            }
          }
        }
      `,
    };

    // 65.1 Structured `<pre>` payload card & empty/stub mount container are eligible and emit
    // status chrome suppression (`data-elaina-slot-origin="1"` + `data-elaina-suppress-status-chrome="1"`)
    const prePayloadCardHtml =
      '<div class="demo-card-box" data-demo="card"><pre>{"tab":1,"items":["a","b"]}</pre></div>';
    const stubMountCardHtml =
      '<div class="demo-inline-mount" data-demo-mount="inline" role="status"></div>';

    assert.equal(
      hostMountMod65.isPureDisplayDialogueBubbleHtml(prePayloadCardHtml),
      false,
      "<pre> payload card must NOT be classified as a pure-display dialogue bubble",
    );
    assert.equal(
      hostMountMod65.isEligibleMultiRoleInlineSlotHtml(prePayloadCardHtml, [multiRoleScript65]),
      true,
      "<pre> payload card must be eligible for multi-role inline promotion",
    );
    assert.equal(
      hostMountMod65.isEligibleMultiRoleInlineSlotHtml(stubMountCardHtml, [multiRoleScript65]),
      true,
      "empty/stub mount container must be eligible for multi-role inline promotion",
    );

    const matchedPre65 = hostMountMod65.findMatchingInteractiveMountScripts(prePayloadCardHtml, [
      multiRoleScript65,
    ]);
    assert.equal(matchedPre65.length, 1, "<pre> payload card must match multi-role script");
    const builtSuppressedHtml65 = hostMountMod65.buildHostMountSlotWidgetHtml(
      prePayloadCardHtml,
      matchedPre65,
      { messageId: 3, title: "Demo Card", suppressHostStatusChrome: true },
    );
    assert.ok(
      builtSuppressedHtml65.includes('data-elaina-suppress-status-chrome="1"'),
      "suppressHostStatusChrome must emit data-elaina-suppress-status-chrome='1' on .mes_text",
    );
    assert.ok(
      builtSuppressedHtml65.includes('data-elaina-slot-origin="1"') &&
        builtSuppressedHtml65.includes('setAttribute("data-elaina-slot-origin", "1")'),
      "suppressHostStatusChrome must tag initial .mes_text children with data-elaina-slot-origin='1' and emit generic CSS suppression rule",
    );

    // 65.2 Pure-display dialogue bubbles must NEVER be promoted
    const dlgBubbleA =
      '<div class="demo-dlg" data-demo="dlg"><div><span>Alice</span></div><div>Hello there!</div></div>';
    const dlgBubbleB =
      '<div class="la-dlg-card" data-la-speaker="Alice"><div class="la-dlg-body">Good morning.</div></div>';
    assert.equal(
      hostMountMod65.isPureDisplayDialogueBubbleHtml(dlgBubbleA),
      true,
      "class='demo-dlg' data-demo='dlg' must be detected as a pure-display dialogue bubble",
    );
    assert.equal(
      hostMountMod65.isPureDisplayDialogueBubbleHtml(dlgBubbleB),
      true,
      "class='la-dlg-card' data-la-speaker='Alice' must be detected as a pure-display dialogue bubble",
    );
    assert.equal(
      hostMountMod65.isEligibleMultiRoleInlineSlotHtml(dlgBubbleA, [multiRoleScript65]),
      false,
      "pure-display dialogue bubble A must NOT be eligible for multi-role inline promotion",
    );
    assert.equal(
      hostMountMod65.isEligibleMultiRoleInlineSlotHtml(dlgBubbleB, [multiRoleScript65]),
      false,
      "pure-display dialogue bubble B must NOT be eligible for multi-role inline promotion",
    );

    // 65.3 Pure `insertBefore`-anchor `<details>` is NOT promoted, while interactive `<details>` IS promoted
    const anchorDetailsHtml =
      '<details class="demo-fold"><summary>Fold Title</summary><div>Plain prose inside foldout.</div></details>';
    const interactiveDetailsHtml =
      '<details class="demo-secret-card"><summary>Hidden Scene</summary><div>Locked content body.</div></details>';
    assert.equal(
      hostMountMod65.isEligibleMultiRoleInlineSlotHtml(anchorDetailsHtml, [multiRoleScript65]),
      false,
      "insertBefore-anchor <details> must NOT be promoted by a multi-role status script",
    );
    assert.equal(
      hostMountMod65.isEligibleMultiRoleInlineSlotHtml(interactiveDetailsHtml, [
        interactiveDetailsScript65,
      ]),
      true,
      "interactive <details> with click/mutation binding MUST be eligible for multi-role inline promotion",
    );

    // 65.4 TavernCompatRenderer wiring invariants
    assert.doesNotMatch(
      tavernCompatSrc65,
      /new Set<string>\(dedicatedStatusScriptIds\)/,
      "TavernCompatRenderer must NOT blanket-exclude dedicatedStatusScriptIds from inlineCandidateScripts",
    );
    assert.match(
      tavernCompatSrc65,
      /if \(isPureDisplayDialogueBubbleHtml\(slotHtml\)\) return null;/,
      "TavernCompatRenderer tryPromoteInlineSlot must short-circuit pure-display dialogue bubbles",
    );
    assert.match(
      tavernCompatSrc65,
      /isEligibleMultiRoleInlineSlotHtml\(slotHtml,\s*matched\)/,
      "TavernCompatRenderer must gate multi-role dedicatedStatusScriptIds promotion via isEligibleMultiRoleInlineSlotHtml",
    );
    assert.match(
      tavernCompatSrc65,
      /suppressHostStatusChrome:\s*true/,
      "TavernCompatRenderer must pass suppressHostStatusChrome: true when promoting via a dedicatedStatusScriptIds script",
    );
  }

  // 66. Track 19A: Nested Empty Custom Wrapper Shell Cleanup & Closed Protocol Tag Guard
  {
    // 66a. Nested `<StatusBlock><status1>```...```</status1><status2>```...```</status2></StatusBlock>`
    // extracts cleanly into statusBlocks with zero shell tag leaks in prose and zero false `未闭合协议块`
    const nestedStatusSample66 = [
      "清晨的薄雾正慢慢散去，窗台上的风铃轻轻晃动了一声。",
      "",
      "<StatusBlock>",
      "<status1>",
      "```",
      "姓名: 旅人",
      "年龄: 18",
      "```",
      "</status1>",
      "<status2>",
      "```",
      "姓名: 角色A",
      "好感度: 20",
      "```",
      "</status2>",
      "</StatusBlock>",
    ].join("\n");

    const extractedNested66 = rich.extractTheaterStatusBlocks(nestedStatusSample66, "auto", false);
    assert.ok(
      extractedNested66.statusBlocks.length >= 2,
      `Expected >= 2 extracted statusBlocks from nested StatusBlock, got ${extractedNested66.statusBlocks.length}`,
    );
    assert.ok(
      extractedNested66.prose.includes("清晨的薄雾正慢慢散去"),
      "Story prose before nested StatusBlock must be preserved",
    );
    assert.ok(
      !/<\/?(?:StatusBlock|status1|status2)\b/i.test(extractedNested66.prose),
      `Nested empty wrapper tags must not leak into prose, got: ${extractedNested66.prose}`,
    );
    assert.equal(
      (extractedNested66.inlineFoldBlocks ?? []).filter((b) =>
        b.summary.includes("未闭合协议块"),
      ).length,
      0,
      "Closed nested StatusBlock must emit ZERO 未闭合协议块 fold blocks",
    );

    // 66a2. Arbitrary nested non-HTML custom wrappers emptied by fenced-code extraction collapse cleanly
    // inside-out without touching standard HTML tags or emitting false `未闭合协议块`
    const arbitraryNestedSample66 = [
      "夜风拂过长廊的落地窗。",
      "",
      "<SheetOuter>",
      "<paneAlpha>",
      "```",
      "姓名: 旅人",
      "年龄: 18",
      "职业: 游侠",
      "```",
      "</paneAlpha>",
      "<paneBeta>",
      "```",
      "姓名: 角色A",
      "好感度: 20",
      "位置: 庭院",
      "```",
      "</paneBeta>",
      "</SheetOuter>",
    ].join("\n");
    const extractedArbitrary66 = rich.extractTheaterStatusBlocks(
      arbitraryNestedSample66,
      "auto",
      false,
    );
    assert.ok(
      extractedArbitrary66.statusBlocks.length >= 2,
      `Expected >= 2 statusBlocks from arbitrary nested fenced sheets, got ${extractedArbitrary66.statusBlocks.length}`,
    );
    assert.ok(
      !/<\/?(?:SheetOuter|paneAlpha|paneBeta)\b/i.test(extractedArbitrary66.prose),
      `Arbitrary nested empty custom wrapper tags must collapse cleanly, got: ${extractedArbitrary66.prose}`,
    );
    assert.equal(
      (extractedArbitrary66.inlineFoldBlocks ?? []).filter((b) =>
        b.summary.includes("未闭合协议块"),
      ).length,
      0,
      "Collapsed arbitrary nested custom wrapper must emit ZERO 未闭合协议块 fold blocks",
    );

    // 66b. Genuinely closed custom protocol tag with non-empty text is NOT mislabeled as 未闭合协议块
    const closedCustomNoteSample66 = [
      "走廊尽头传来一阵轻快的脚步声。",
      "",
      "<CustomNote>保留内容</CustomNote>",
    ].join("\n");
    const extractedClosedNote66 = rich.extractTheaterStatusBlocks(
      closedCustomNoteSample66,
      "auto",
      false,
    );
    assert.equal(
      (extractedClosedNote66.inlineFoldBlocks ?? []).filter((b) =>
        b.summary.includes("未闭合协议块"),
      ).length,
      0,
      "Closed <CustomNote>保留内容</CustomNote> must NOT be mislabeled as 未闭合协议块",
    );
    assert.ok(
      extractedClosedNote66.prose.includes("保留内容"),
      "Closed <CustomNote> content must not be discarded",
    );

    // 66c. Genuinely unclosed trailing protocol tag STILL emits `未闭合协议块 <ta_hub>` (isTruncated: true)
    const unclosedHubSample66 = [
      "她正欲开口，却被突然响起的钟声打断。",
      "",
      "<ta_hub>",
      '{"version":1,"hp":50',
    ].join("\n");
    const extractedUnclosed66 = rich.extractTheaterStatusBlocks(
      unclosedHubSample66,
      "auto",
      false,
    );
    const truncFold66 = (extractedUnclosed66.inlineFoldBlocks ?? []).find(
      (b) => b.isTruncated === true && b.summary.includes("未闭合协议块 <ta_hub>"),
    );
    assert.ok(
      truncFold66,
      `Genuinely unclosed trailing <ta_hub> must still emit 未闭合协议块 <ta_hub> with isTruncated: true`,
    );
  }

  // 67. Explicit-Only Branch Tree Fork Tracking, Edited-Reroll Exclusion & Double-Tap `D` Delete
  {
    const branchLayoutSrcPath = join(
      webRoot,
      "src",
      "UI",
      "Theater",
      "theaterBranchTreeLayout.ts",
    );
    const outBranchLayoutPath = join(tempDir, "theaterBranchTreeLayout.mjs");
    writeFileSync(outBranchLayoutPath, transpileForNode(branchLayoutSrcPath), "utf8");
    const branchLayout = await import(
      `${pathToFileURL(outBranchLayoutPath).href}?t=${Date.now()}`
    );

    const mkNode = (id, parentId, userInput, branchOrigin = undefined) => ({
      id,
      parentId,
      userInput,
      ...(branchOrigin ? { extra: { elaina_branch_origin: branchOrigin } } : {}),
      stageTurn: { id, role: "stage", beats: [{ displayText: `正文 ${id}` }] },
      createdAt: "2026-12-30T00:00:00Z",
    });

    // 67a. Edited-prompt regenerate (`润色 + 再演`, stamped `"reroll"` or legacy off-active dead leaf)
    //      MUST NEVER create a fork point; only explicit `"fork"` (or multi-chapter split) counts.
    const nodesWithEditedRerollsAndOneExplicitFork = [
      mkNode("n1", null, undefined),
      // Legacy dead leaves with DIFFERENT userInput (from 润色 + 再演) under n1: MUST NOT be a fork!
      mkNode("n2_edit_old1", "n1", "初版输入"),
      mkNode("n2_edit_old2", "n1", "润色后第二版输入"),
      // Explicit `"reroll"` stamped node under n1: MUST NOT be a fork even with different input!
      mkNode("n2_regen_stamped", "n1", "润色再演版输入", "reroll"),
      mkNode("n2_main", "n1", "定稿输入"),
      mkNode("n3_branchA", "n2_main", "推开书房门"),
      mkNode("n4_branchA", "n3_branchA", "询问钥匙的事"),
      // Explicit user fork (`从此分岔`): 1-turn leaf stamped `"fork"` MUST still count as a true fork!
      mkNode("n3_branchB_explicit", "n2_main", "转身离开公寓", "fork"),
    ];

    const defaultLayout = branchLayout.buildTheaterBranchTreeLayout(
      nodesWithEditedRerollsAndOneExplicitFork,
      "n4_branchA",
      "n4_branchA",
      { showRerollDrafts: false },
    );

    assert.equal(
      defaultLayout.forkPointCount,
      1,
      "Only n2_main (explicit fork) should be a fork point; 润色+再演 drafts under n1 must NOT fork",
    );
    assert.equal(
      defaultLayout.totalRerollDraftCount,
      3,
      "All 3 dead reroll/edited-reroll drafts under n1 must fold as drafts",
    );
    assert.equal(
      defaultLayout.foldedRerollDraftCount,
      3,
      "All 3 drafts must be folded by default",
    );
    assert.equal(
      defaultLayout.maxLane,
      1,
      "Single explicit fork must use only lane 1",
    );

    const rowN1 = defaultLayout.rows.find((r) => r.node.id === "n1");
    const rowN2 = defaultLayout.rows.find((r) => r.node.id === "n2_main");
    const rowBranchB = defaultLayout.rows.find((r) => r.node.id === "n3_branchB_explicit");
    assert.equal(rowN1?.isForkPoint, false, "n1 must NOT be marked as a fork point due to 润色+再演 drafts");
    assert.equal(rowN2?.foldedDraftCount, 3, "n2_main must show 3 folded drafts");
    assert.equal(rowN2?.isForkPoint, true, "n2_main must be marked as an explicit fork point");
    assert.equal(rowN2?.forkBranchCount, 2, "n2_main must report 2 real branches");
    assert.equal(rowN2?.forkBranches.length, 2, "n2_main must carry 2 inline forkBranches summaries");
    assert.equal(rowN2?.forkBranches[0]?.onActivePath, true, "First forkBranch summary must be active path");
    assert.equal(rowN2?.forkBranches[0]?.chapterCount, 2, "Active branch chapterCount must be 2");
    assert.equal(rowN2?.forkBranches[1]?.chapterCount, 1, "Explicit 1-turn fork branch chapterCount must be 1");
    assert.equal(rowN2?.forkBranches[1]?.isExplicitFork, true, "Explicit fork branch must flag isExplicitFork");
    assert.equal(rowBranchB?.forkedFromNodeId, "n2_main", "Explicit fork branch must point back to n2_main");

    // 67b. Even an ACTIVE stamped `"reroll"` alongside a continued original branch MUST NOT create a fork point.
    const activeRerollOnly = [
      mkNode("r1", null, undefined),
      mkNode("r2_orig", "r1", "原本台词"),
      mkNode("r3_orig", "r2_orig", "后续"),
      mkNode("r2_reroll_active", "r1", "润色后重演台词", "reroll"),
    ];
    const activeRerollLayout = branchLayout.buildTheaterBranchTreeLayout(
      activeRerollOnly,
      "r2_reroll_active",
      "r2_reroll_active",
      { showRerollDrafts: false },
    );
    assert.equal(
      activeRerollLayout.forkPointCount,
      0,
      "Active stamped reroll (润色再演) must NEVER turn its parent into a fork point",
    );

    // 67c. Source invariants: double-tap `D` quick single-page delete, Rust origin stamping,
    //      token-safe fork colors (zero broken Tailwind `dark:` classes in TheaterBranchTree).
    const shortcutsSrc67 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterKeyboardShortcuts.ts"),
      "utf8",
    );
    const branchTreeSrc67 = readFileSync(
      join(webRoot, "src", "UI", "Theater", "TheaterBranchTree.tsx"),
      "utf8",
    );
    assert.match(
      shortcutsSrc67,
      /doubleTapDeleteRef[\s\S]*?!e\.shiftKey && \(e\.key === "d" \|\| e\.key === "D"\)[\s\S]*?if \(e\.repeat\) return;[\s\S]*?handleQuickDeleteCurrentPage\(nodeId, "single"\)/,
      "useTheaterKeyboardShortcuts must support double-tap D single-page delete guarded against e.repeat",
    );
    assert.match(branchTreeSrc67, /仅看分叉点/, "TheaterBranchTree must provide 仅看分叉点 view");
    assert.match(branchTreeSrc67, /定位分叉点/, "TheaterBranchTree must provide 定位分叉点 jump button");
    assert.match(branchTreeSrc67, /--th-fork-accent/, "TheaterBranchTree must use semantic --th-fork-accent token");
    assert.doesNotMatch(
      branchTreeSrc67,
      /\bdark:/,
      "TheaterBranchTree must NOT use Tailwind dark: classes (use --th-* semantic tokens instead)",
    );
  }

  // 68. Sandbox Live `window.message_id` & Floor/MVU `message_updated` Dispatch
  {
    const bridgeSrc68 = readFileSync(join(webRoot, "src", "Sandbox", "tavernBridge.ts"), "utf8");
    assert.match(
      bridgeSrc68,
      /Object\.defineProperty\(win,\s*"message_id",\s*\{[\s\S]*?get:\s*\(\)\s*=>\s*currentMessageId/,
      "tavernBridge must expose live `window.message_id` backed by `currentMessageId` so floor-scoped MVU widgets do not fall back to `getLastMessageId()`",
    );
    assert.match(
      bridgeSrc68,
      /if \(statChanged \|\| messageIdChanged\) \{\s*emitMvuUpdateEnded\(statData, prevStat, false\);\s*\}\s*if \(messageIdChanged \|\| activeMessageChanged \|\| statChanged\) \{\s*emitFromHost\("message_updated", currentMessageId\);\s*\}/,
      "tavernBridge patchState must emit both MVU update-ended and `message_updated` when floor/message/statData changes",
    );
  }

  console.log("Theater Tavern compatibility & dynamic stage checks passed.");
} finally {
  rmSync(tempDir, { recursive: true, force: true });
}
