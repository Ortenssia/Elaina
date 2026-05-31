import { useEffect, useState } from "react";
import { type CharacterCard, AGENT_PRESETS } from "../dialogues/agents";
import { commandBus } from "../Service/commandBus";


interface WorldBookSummonModalProps {
  show: boolean;
  onClose: () => void;
  characterPool: Record<string, CharacterCard>;
  onSummonSuccess: (card: CharacterCard) => void;
}

export default function WorldBookSummonModal({
  show,
  onClose,
  characterPool,
  onSummonSuccess,
}: WorldBookSummonModalProps) {
  const [worldBookEntries, setWorldBookEntries] = useState<any[]>([]);
  const [searchQuery, setSearchQuery] = useState("");
  const [summoning, setSummoning] = useState(false);
  const [summonStatus, setSummonStatus] = useState("");

  // Load World Book entries on mount/show
  useEffect(() => {
    const loadWorldBook = async () => {
      try {
        const entries = await commandBus.getLoreEntries();
        setWorldBookEntries(entries);
      } catch (e) {
        console.error("Failed to load world book entries:", e);
      }
    };
    if (show) {
      loadWorldBook();
    }
  }, [show]);

  // Helper: match world book entry to a known preset
  const getPresetMatch = (key: string): string | null => {
    const lowerKey = key.toLowerCase();
    if (lowerKey.includes("伊蕾娜") || lowerKey.includes("イレイナ")) return "elaina";
    if (lowerKey.includes("沙耶") || lowerKey.includes("サヤ")) return "saya";
    if (lowerKey.includes("艾姆妮西亚") || lowerKey.includes("阿姆内西亚") || lowerKey.includes("アムネシア")) return "amnesia";
    if (lowerKey.includes("席拉") || lowerKey.includes("シーラ")) return "sheila";
    if (lowerKey.includes("芙兰") || lowerKey.includes("弗兰") || lowerKey.includes("フラン")) return "fran";
    if (lowerKey.includes("米娜") || lowerKey.includes("ミナ")) return "mina";
    if (lowerKey.includes("艾丝黛儿") || lowerKey.includes("エステル")) return "estelle";
    return null;
  };

  // Helper: Synthesize character card using LLM
  const handleSummonCharacter = async (key: string, value: string) => {
    const cleanKey = key.split(",")[0].trim();
    setSummoning(true);
    setSummonStatus(`正在为 [${cleanKey}] 编织角色灵魂...`);
    try {
      const presetId = getPresetMatch(key);
      if (presetId) {
        setSummonStatus(`🎉 检测到内置高品质角色预设，已直接激活！`);
        const presetCard = AGENT_PRESETS[presetId];
        if (presetCard) {
          onSummonSuccess(presetCard);
        }
        setTimeout(() => setSummoning(false), 1500);
        return;
      }

      const systemPrompt = `你是一个高精度的 JSON 生成器。请根据给出的世界书（关于《魔女之旅》）词条，生成一个符合角色扮演规格（SillyTavern V2）的 AI 伴侣角色设定 JSON。
如果输入的词条描述的不是具体的人物实体（例如是一个国家、一本书、物品、魔法或传说），请发挥想象力，以该实体的【代言人、拟人化化身、守护精灵或统治者】为形象生成角色卡设定，千万不要直接生成一段说明文！
请严格输出一个符合以下接口的纯 JSON，不要有任何 Markdown 代码块（如 \`\`\`json 等）或多余的文字，确保能直接被 JSON.parse 解析：

interface GamePersonality {
  werewolf: string; // 狼人杀模式策略与行为风格（100字左右）
  trpg: string;     // 跑团模式冒险/RP风格（100字左右）
  freeChat: string; // 自由聊天社交风格（100字左右）
}

interface CharacterCard {
  id: string; // 唯一的短英文字符串ID，由拼音或英文小写组成，例如: priscilla
  name: string; // 角色名字，格式为: 名字 (拼音/假名/英文)，例如: 普莉希拉 (Priscilla)
  emoji: string; // 代表角色的单个 Emoji 表情
  color: string; // 角色代表色，格式如 rgba(x,y,z,0.3)
  personality: string; // 逗号分隔的性格标签，如：温柔, 坚韧, 理性, 稍显迟钝
  scenario: string; // 背景设定和世界观剧情描述（150字左右），基于给出的世界书内容
  firstMessage: string; // 首次发言模板（双语），必须包含 【MOOD】、【ACTION】、【JA】（日文）、【ZH】（中文） 标签。JA部分可以用简单的日文打招呼代替，但格式必须严格一致。
  exampleDialogue: string; // few-shot 示例对话，用 {{user}} 和 {{char}} 代表发言人，包含情绪、动作和中日双语/或中文，至少包含两轮完整对话
  gamePersonality: GamePersonality;
  systemPrompt: string; // 系统提示词，用于指导大模型扮演该角色。内容需明确指示其在特定模式下使用中日双语（格式：【MOOD】、【ACTION】、【JA】、【ZH】）进行回复，并强调绝对沉浸、禁止跳戏。
}
【极其重要】
1. 必须输出合法的 JSON 格式。任何属性名称 and 字符串类型的属性值都必须使用双引号包裹。
2. 绝对不能在字符串属性内部包含真实的物理换行符，多行文本必须使用 \\n 进行转义！
3. 字符串内部如果包含双引号，必须转义为 \\"。
4. 绝对不要在输出的 JSON 之外包含任何 Markdown 标记（如 \`\`\`json）或额外的解释与前言文字。`;

      const userMessage = `世界书词条 key: "${key}"
      世界书词条内容: "${value}"`;

      const reply = await commandBus.sendCustomAgentMessage({
        provider: "",
        model: "",
        system_prompt: systemPrompt,
        messages: [{ role: "user", content: userMessage }],
      });

      let jsonStr = reply.trim();
      console.log("Raw LLM Summon Reply:", reply);

      if (!jsonStr) {
        throw new Error("大模型返回的内容为空。请检查大模型接口配置或网络连接。");
      }

      const firstBrace = jsonStr.indexOf("{");
      const lastBrace = jsonStr.lastIndexOf("}");
      
      if (firstBrace === -1) {
        throw new Error(`大模型未返回合法的 JSON 格式。返回内容：\n${reply.slice(0, 300)}`);
      }
      
      if (lastBrace === -1 || lastBrace < firstBrace) {
        throw new Error("大模型返回的 JSON 不完整（可能因为超过 Token 限制被截断）。请重试或更换模型。");
      }

      jsonStr = jsonStr.substring(firstBrace, lastBrace + 1);

      // Robustly escape physical newlines inside JSON string properties
      let cleanedJson = "";
      let inString = false;
      let escape = false;
      for (let i = 0; i < jsonStr.length; i++) {
        const char = jsonStr[i];
        if (char === '"' && !escape) {
          inString = !inString;
        }
        if (char === '\\' && !escape) {
          escape = true;
        } else {
          escape = false;
        }

        if (inString && (char === '\n' || char === '\r')) {
          if (char === '\n') {
            cleanedJson += '\\n';
          }
        } else {
          cleanedJson += char;
        }
      }
      jsonStr = cleanedJson;

      let card;
      try {
        card = JSON.parse(jsonStr);
      } catch (parseErr) {
        console.error("JSON parse error for string:", jsonStr);
        throw new Error(`解析 JSON 失败：${parseErr instanceof Error ? parseErr.message : String(parseErr)}。请检查模型输出是否符合 JSON 规范。`);
      }

      // Sanitize card.id to ensure it is alphanumeric and lowercase (safe for keys and names)
      if (card.id) {
        card.id = card.id
          .toLowerCase()
          .replace(/[^a-z0-9_-]/g, "")
          .trim();
      }
      if (!card.id) {
        card.id = "custom_" + Math.floor(Math.random() * 1000000);
      }

      // Validation
      if (!card.id || !card.name || !card.personality || !card.scenario || !card.firstMessage) {
        throw new Error("Synthesized card is missing critical fields");
      }

      onSummonSuccess(card);

      setSummonStatus(`🎉 [${card.name}] 召唤成功！已编入可用伴侣池。`);
      setTimeout(() => setSummoning(false), 2000);
    } catch (e) {
      console.error("Failed to summon character:", e);
      setSummonStatus(`❌ 召唤失败：${e instanceof Error ? e.message : String(e)}。`);
      setTimeout(() => setSummoning(false), 3000);
    }
  };

  if (!show) return null;

  return (
    <>
      <div className="absolute inset-0 bg-slate-950/80 backdrop-blur-md z-50 flex items-center justify-center p-8 animate-scaleUp">
        <div className="bg-slate-900 border border-white/15 rounded-2xl w-full max-w-[900px] h-[85vh] flex flex-col overflow-hidden shadow-[0_24px_80px_rgba(0,0,0,0.8)] text-left">
          {/* Modal Header */}
          <div className="flex justify-between items-center border-b border-white/10 px-6 py-4">
            <div className="flex items-center gap-2">
              <span className="text-2xl">📖</span>
              <div>
                <h4 className="text-lg font-bold text-amber-200">世界书角色召唤大阵</h4>
                <p className="text-xs text-zinc-400">
                  检索世界书中的 73 条设定，并一键召唤为 AI 角色加入可用卡池。
                </p>
              </div>
            </div>
            <button
              onClick={onClose}
              className="text-zinc-400 hover:text-white text-2xl transition-colors"
            >
              ×
            </button>
          </div>

          {/* Search Input */}
          <div className="p-4 border-b border-white/5 bg-white/5 flex gap-2">
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="输入名字、国名、关键词过滤世界书条目..."
              className="flex-1 bg-black/40 border border-white/10 rounded-xl px-4 py-2.5 text-sm focus:outline-none focus:border-amber-500/50 text-zinc-100 placeholder-zinc-500"
            />
            {searchQuery && (
              <button
                onClick={() => setSearchQuery("")}
                className="px-3 bg-white/5 hover:bg-white/10 text-xs rounded-xl border border-white/10"
              >
                清除
              </button>
            )}
          </div>

          {/* Entries List */}
          <div className="flex-1 overflow-y-auto p-6 grid grid-cols-2 gap-4">
            {worldBookEntries
              .filter(
                (entry) =>
                  entry.key.toLowerCase().includes(searchQuery.toLowerCase()) ||
                  entry.value.toLowerCase().includes(searchQuery.toLowerCase())
              )
              .map((entry, idx) => {
                const presetId = getPresetMatch(entry.key);
                const isSummoned = presetId
                  ? true
                  : !!Object.values(characterPool).find((c) =>
                      c.name.includes(entry.key.split(",")[0])
                    );

                return (
                  <div
                    key={idx}
                    className="bg-white/5 border border-white/10 rounded-xl p-4 flex flex-col justify-between hover:border-amber-500/30 transition-all hover:bg-white/10"
                  >
                    <div>
                      <div className="flex items-center justify-between mb-2">
                        <span className="font-bold text-amber-100 text-sm truncate max-w-[70%]">
                          {entry.key.replace(/,/g, " | ")}
                        </span>
                        <span
                          className={`text-[10px] px-1.5 py-0.5 rounded ${
                            isSummoned ? "bg-emerald-500/20 text-emerald-300" : "bg-zinc-500/20 text-zinc-400"
                          }`}
                        >
                          {isSummoned ? "已唤醒/在池" : "未唤醒"}
                        </span>
                      </div>
                      <p className="text-xs text-zinc-400 line-clamp-3 leading-relaxed mb-4">
                        {entry.value}
                      </p>
                    </div>

                    <div className="flex justify-end pt-2 border-t border-white/5">
                      {isSummoned ? (
                        <span className="text-[11px] text-emerald-400/70 font-semibold py-1">
                          ✨ 角色已在备选池中
                        </span>
                      ) : (
                        <button
                          onClick={() => handleSummonCharacter(entry.key, entry.value)}
                          className="px-3 py-1 bg-gradient-to-r from-amber-600 to-orange-600 hover:from-amber-500 hover:to-orange-500 text-white font-bold rounded-lg text-xs transition-all shadow-[0_2px_6px_rgba(245,158,11,0.2)]"
                        >
                          🔮 召唤角色
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
          </div>
        </div>
      </div>

      {/* Summoning Loading Overlay */}
      {summoning && (
        <div className="absolute inset-0 bg-slate-950/90 backdrop-blur-md z-[60] flex flex-col items-center justify-center gap-6">
          <div className="relative w-40 h-40 flex items-center justify-center animate-spin [animation-duration:8s]">
            <svg
              width="150"
              height="150"
              viewBox="0 0 100 100"
              className="text-amber-500 drop-shadow-[0_0_20px_rgba(245,158,11,0.6)]"
            >
              <circle cx="50" cy="50" r="45" fill="none" stroke="currentColor" strokeWidth="1.5" strokeDasharray="3 3" />
              <circle cx="50" cy="50" r="40" fill="none" stroke="currentColor" strokeWidth="0.8" />
              <polygon points="50,5 89,72 11,72" fill="none" stroke="currentColor" strokeWidth="1" />
              <polygon points="50,95 11,28 89,28" fill="none" stroke="currentColor" strokeWidth="1" />
              <circle cx="50" cy="50" r="20" fill="none" stroke="currentColor" strokeWidth="1" strokeDasharray="1 1" />
            </svg>
            <div className="absolute text-2xl animate-bounce">🔮</div>
          </div>

          <div className="text-zinc-200 text-base font-bold tracking-widest text-center max-w-[500px] leading-relaxed border-t border-white/10 pt-4 flex flex-col gap-2">
            <span className="font-serif text-amber-200 animate-pulse">{summonStatus}</span>
            <span className="text-xs text-zinc-500">
              大模型正在解析世界书条目背景，撰写其情绪、口癖及狼人杀与跑团策略设定...
            </span>
          </div>
        </div>
      )}
    </>
  );
}
