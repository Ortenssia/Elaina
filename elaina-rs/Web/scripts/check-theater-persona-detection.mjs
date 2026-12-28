#!/usr/bin/env node
/**
 * Unit tests for `Web/src/UI/Theater/utils/cardNativeUserDetector.ts` mirroring
 * Rust `detect_card_native_user_profile` / `detect_card_native_user_profile_for_opening`
 * across P1-01 (section-noun rejection, body-first extraction, profile/name decoupling)
 * and P1-02 (opening-aware conditional lorebook matching).
 */
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const detectorSrcPath = join(
  webRoot,
  "src",
  "UI",
  "Theater",
  "utils",
  "cardNativeUserDetector.ts",
);

function loadDetectorModule() {
  const tempDir = mkdtempSync(join(tmpdir(), "elaina-persona-detector-"));
  const outPath = join(tempDir, "cardNativeUserDetector.mjs");
  const transpiled = ts.transpileModule(readFileSync(detectorSrcPath, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText;
  writeFileSync(outPath, transpiled, "utf8");
  return {
    tempDir,
    url: pathToFileURL(outPath).href,
  };
}

function makeCard(overrides = {}) {
  return {
    id: "card_test",
    name: "测试角色卡",
    description: "",
    personality: "",
    scenario: "",
    firstMes: "",
    alternateGreetings: [],
    tags: [],
    visualKind: "card_avatar",
    memoryScope: "isolated",
    lorebook: [],
    ...overrides,
  };
}

function makeEntry(overrides = {}) {
  return {
    id: "wb_1",
    name: "",
    keys: [],
    secondaryKeys: [],
    content: "",
    enabled: true,
    constant: false,
    selective: false,
    selectiveLogic: "and_any",
    useRegex: false,
    caseSensitive: false,
    matchWholeWords: false,
    ...overrides,
  };
}

async function main() {
  const { tempDir, url } = loadDetectorModule();
  try {
    const { detectCardNativeUserProfile } = await import(url);

    // 1. P1-01: Section-noun titles (`主角设定`, `主角档案`, `主角基础信息`) with explicit body `姓名: 林秋`
    for (const title of ["主角设定", "主角档案", "主角基础信息"]) {
      const card = makeCard({
        lorebook: [
          makeEntry({
            name: title,
            constant: true,
            content: "基础信息\n姓名: 林秋\n性别: 女\n身份: 皇家学院炼金术士",
          }),
        ],
      });
      const res = detectCardNativeUserProfile(card);
      assert.deepEqual(res, {
        source: `世界书「${title}」`,
        detectedName: "林秋",
      });
    }

    // 2. P1-01: `主角设定` with NO concrete name (`食髓知味` style) -> detects profile, `detectedName === null`
    const shisuiStyle = makeCard({
      name: "食髓知味",
      firstMes: "",
      alternateGreetings: ["开场白一：{{user}}的剑尖拖在玄武岩地面上。"],
      lorebook: [
        makeEntry({
          name: "主角设定",
          constant: true,
          content:
            "<protagonist>\n身份: 人类帝国太子, 代行王命, 讨魔勇者, 七日后加冕\n生理年龄: 十六岁\n</protagonist>",
        }),
      ],
    });
    assert.deepEqual(detectCardNativeUserProfile(shisuiStyle, shisuiStyle.alternateGreetings[0]), {
      source: "世界书「主角设定」",
      detectedName: null,
    });

    // 3. P1-01: Multi-character entry (`角色一: {{user}}` with `姓名: {{user}}`, `角色二: 顾凛`)
    //    MUST NOT steal NPC `顾凛`.
    const multiChar = makeCard({
      lorebook: [
        makeEntry({
          name: "主角",
          constant: true,
          content:
            "角色一：{{user}}\n基础信息:\n姓名: {{user}}\n年龄: 20岁\n性别: 男\n\n角色二：顾凛\n基础信息:\n姓名: 顾凛\n性别: 女",
        }),
      ],
    });
    assert.deepEqual(detectCardNativeUserProfile(multiChar), {
      source: "世界书「主角」",
      detectedName: null,
    });

    // 4. P1-01: Body fields (`真名:`, `Name:`, `你扮演<Name>`, `# 主角档案 <Name>`), clean bilingual,
    //    and rejection of mixed-language junk, placeholders, multi-clause descriptions, NPCs, examples, disabled.
    const latinCard = makeCard({
      lorebook: [
        makeEntry({
          name: "User Profile",
          constant: true,
          content: "Name: Elena Vance\nAge: 21\nGender: Female",
        }),
      ],
    });
    assert.equal(detectCardNativeUserProfile(latinCard)?.detectedName, "Elena Vance");

    const bilingualClean = makeCard({
      lorebook: [
        makeEntry({
          name: "主角档案",
          constant: true,
          content: "- 真名：艾莉丝 (Alice)\n- 性别：女",
        }),
      ],
    });
    assert.equal(detectCardNativeUserProfile(bilingualClean)?.detectedName, "艾莉丝");

    const roleplayBody = makeCard({
      lorebook: [
        makeEntry({
          name: "主角基础信息",
          constant: true,
          content: "身份: 见习骑士\n你扮演林秋，是一名初出茅庐的少年。",
        }),
      ],
    });
    assert.equal(detectCardNativeUserProfile(roleplayBody)?.detectedName, "林秋");

    const roleplayPossessive = makeCard({
      lorebook: [
        makeEntry({
          name: "主角基础信息",
          constant: true,
          content: "身份: 见习骑士\n你扮演林秋的哥哥，在王都担任护卫。",
        }),
      ],
    });
    assert.equal(detectCardNativeUserProfile(roleplayPossessive)?.detectedName, null);

    for (const bogus of [
      "Player_01",
      "Alice林",
      "{{user}}",
      "未知",
      "自定义",
      "主角",
      "玩家",
      "设定",
      "档案",
      "基础信息",
      "一个在异世界流浪的普通高中生",
    ]) {
      const card = makeCard({
        lorebook: [
          makeEntry({
            name: "主角档案",
            constant: true,
            content: `姓名: ${bogus}\n性别: 女`,
          }),
        ],
      });
      assert.equal(
        detectCardNativeUserProfile(card)?.detectedName,
        null,
        `must reject bogus name candidate: ${bogus}`,
      );
    }

    const noFalsePositives = makeCard({
      description: "一名温柔的旅店老板娘。",
      lorebook: [
        makeEntry({
          id: "wb_npc",
          name: "[绿灯·女主] 夏青荷完整档案",
          constant: true,
          content: "姓名: 夏青荷\n性别: 女",
        }),
        makeEntry({
          id: "wb_rule",
          name: "玩家行为审查与支配规则",
          constant: true,
          content: "本规则约束用户身份与行为合法性。",
        }),
        makeEntry({
          id: "wb_example",
          name: "主角档案（示例）",
          constant: true,
          content:
            "（这是示例主角{{user}}的档案；用自定义主角时以你填报的档案为准，忽略本条目。）姓名: 路人甲",
        }),
        makeEntry({
          id: "wb_disabled",
          name: "主角设定",
          constant: true,
          enabled: false,
          content: "姓名: 林秋\n性别: 女",
        }),
      ],
    });
    assert.equal(detectCardNativeUserProfile(noFalsePositives), null);

    // 5. P1-02: Dual-opening conditional protagonist matching (regex `/.../`, case sensitivity,
    //    selective + secondaryKeys, unmatched opening returns null).
    const dualCard = makeCard({
      name: "双开场测试",
      firstMes: "【Aroute】晨光洒进北塔教室，{{user}}推开了窗。",
      alternateGreetings: [
        "【Broute】雨夜的旧图书馆里，{{user}}翻开了密封卷宗。",
        "【Croute】自由沙盒开局，{{user}}独自踏上旅途。",
      ],
      lorebook: [
        makeEntry({
          id: "wb_a",
          name: "主角设定（A线）",
          keys: ["Aroute"],
          caseSensitive: true,
          constant: false,
          content: "姓名: 林秋\n性别: 女\n身份: 北塔炼金生",
        }),
        makeEntry({
          id: "wb_b",
          name: "主角设定（B线）",
          keys: ["/broute/i"],
          secondaryKeys: ["图书馆"],
          selective: true,
          selectiveLogic: "and_any",
          constant: false,
          content: "姓名: 苏晴\n性别: 女\n身份: 旧馆档案员",
        }),
      ],
    });

    // Opening A -> 林秋
    assert.deepEqual(detectCardNativeUserProfile(dualCard, dualCard.firstMes), {
      source: "世界书「主角设定（A线）」",
      detectedName: "林秋",
    });
    // Default (omitted openingText -> firstMes) -> 林秋
    assert.equal(detectCardNativeUserProfile(dualCard)?.detectedName, "林秋");
    // Case-sensitive mismatch on lowercase `aroute` -> null
    assert.equal(detectCardNativeUserProfile(dualCard, "aroute lower case"), null);
    // Opening B -> 苏晴 (NOT 林秋!)
    assert.deepEqual(detectCardNativeUserProfile(dualCard, dualCard.alternateGreetings[0]), {
      source: "世界书「主角设定（B线）」",
      detectedName: "苏晴",
    });
    // Opening B missing secondary key `图书馆` -> null
    assert.equal(detectCardNativeUserProfile(dualCard, "【Broute】雨夜的街道"), null);
    // Opening C (matches neither) -> null (does NOT bind 林秋 or 苏晴)
    assert.equal(detectCardNativeUserProfile(dualCard, dualCard.alternateGreetings[1]), null);
    // Explicit null opening -> constant-only -> null
    assert.equal(detectCardNativeUserProfile(dualCard, null), null);

    // Style/script tags inside opening must not trigger false keyword hits.
    assert.equal(
      detectCardNativeUserProfile(
        dualCard,
        "<style>.Aroute { color: red; }</style><p>普通走廊</p>",
      ),
      null,
    );

    // 6. Constant protagonist + conditional route override: matched conditional wins on Route B,
    //    constant entry wins on Route C.
    const hybridCard = makeCard({
      lorebook: [
        makeEntry({
          id: "wb_const",
          name: "主角设定",
          constant: true,
          content: "身份: 人类帝国太子\n性别: 男",
        }),
        makeEntry({
          id: "wb_route_b",
          name: "主角档案（B线）",
          keys: ["Broute"],
          constant: false,
          content: "姓名: 苏晴\n性别: 女",
        }),
      ],
    });
    assert.deepEqual(detectCardNativeUserProfile(hybridCard, "【Broute】开启B线"), {
      source: "世界书「主角档案（B线）」",
      detectedName: "苏晴",
    });
    assert.deepEqual(detectCardNativeUserProfile(hybridCard, "【Croute】普通线"), {
      source: "世界书「主角设定」",
      detectedName: null,
    });

    // 7. Interactive opening character-creator UI (Vue SFC + raw HTML `<input>`), multi-opening
    //    isolation, and zero false positives on ordinary status-bar widgets.
    const vueCreatorCard = makeCard({
      name: "不能让姐姐知道的秘密契约",
      firstMes: "<OpeningPlaceHolder/>",
      alternateGreetings: ["普通纯文字开场，无表单。"],
      regexScripts: [
        {
          id: "rx_hide",
          name: "对AI隐藏开局表单界面",
          enabled: true,
          findRegex: "<OpeningPlaceHolder/>",
          replaceString: "",
          promptOnly: true,
          markdownOnly: false,
        },
        {
          id: "rx_form",
          name: "开局表单界面",
          enabled: true,
          findRegex: "<OpeningPlaceHolder/>",
          replaceString:
            `\`\`\`html\n<script type="module">createElementVNode("input",{"onUpdate:modelValue":v=>name.value=v,placeholder:"输入姓名"});const t="进入 Liaison 自定义开局";</script>${" ".repeat(80)}\n\`\`\``,
          markdownOnly: true,
          promptOnly: false,
        },
      ],
    });
    assert.deepEqual(detectCardNativeUserProfile(vueCreatorCard, "<OpeningPlaceHolder/>"), {
      source: "开局创角界面「开局表单界面」",
      detectedName: null,
    });
    assert.equal(detectCardNativeUserProfile(vueCreatorCard, "普通纯文字开场，无表单。"), null);

    const statusOnlyCard = makeCard({
      name: "普通状态栏卡",
      firstMes: "你好。<StatusPlaceHolderImpl/>",
      regexScripts: [
        {
          id: "rx_sb",
          name: "状态栏界面",
          enabled: true,
          findRegex: "<StatusPlaceHolderImpl/>",
          replaceString: `<html><body><input placeholder="搜索背包" /><div>主角状态</div>${" ".repeat(120)}</body></html>`,
          markdownOnly: true,
          promptOnly: false,
        },
      ],
    });
    assert.equal(detectCardNativeUserProfile(statusOnlyCard), null);

    console.log("PASS check-theater-persona-detection.mjs (all P1-01, P1-02 & opening-creator cases passed)");
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
