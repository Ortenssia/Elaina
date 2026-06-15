import { useState } from "react";
import { type CharacterCard } from "../dialogues/agents";
import { type GameMode } from "../dialogues/games";
import { playClickSound } from "../Service/soundEffects";

function shuffleArray<T>(array: T[]): T[] {
  const arr = [...array];
  for (let i = arr.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [arr[i], arr[j]] = [arr[j], arr[i]];
  }
  return arr;
}

interface GameSetupLobbyProps {
  characterPool: Record<string, CharacterCard>;
  onStartGame: (
    mode: GameMode,
    chosenAgentIds: string[],
    werewolfPlayerCount?: number,
    werewolfPlayerRoleChoice?: string
  ) => void;
  onResumeGame?: () => void;
  onImportLegacyWerewolf?: () => void;
  onStartAuthoritativeWerewolf?: (role: string) => void;
  onStartAuthoritativeTrpg?: () => void;
  hasSavedGame?: boolean;
}

export default function GameSetupLobby({
  characterPool,
  onStartGame,
  onResumeGame,
  onImportLegacyWerewolf,
  onStartAuthoritativeWerewolf,
  onStartAuthoritativeTrpg,
  hasSavedGame,
}: GameSetupLobbyProps) {
  const [lobbySubView, setLobbySubView] = useState<
    "modes" | "setup_free_chat" | "setup_trpg" | "setup_werewolf"
  >("modes");

  // Game setup states
  const [wwPlayerCount, setWwPlayerCount] = useState(7);
  const [wwPlayerRoleChoice, setWwPlayerRoleChoice] = useState<string>("random");
  const [wwSelectedAgents, setWwSelectedAgents] = useState<string[]>([
    "elaina",
    "saya",
    "amnesia",
    "sheila",
    "fran",
    "mina",
  ]);
  const [chatSelectedAgents, setChatSelectedAgents] = useState<string[]>([
    "elaina",
    "saya",
  ]);

  return (
    <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
      {lobbySubView === "modes" && (
        <div className="flex-1 overflow-y-auto p-8 flex flex-col gap-6">
          {hasSavedGame && onResumeGame && (
            <div className="p-4 bg-gradient-to-r from-purple-950/40 to-indigo-950/40 border border-purple-500/25 rounded-2xl flex justify-between items-center shadow-[0_4px_24px_rgba(147,51,234,0.15)] animate-pulse border-dashed">
              <div className="flex items-center gap-3">
                <span className="text-2xl animate-bounce">💾</span>
                <div>
                  <h4 className="text-sm font-bold bg-gradient-to-r from-purple-200 to-indigo-200 bg-clip-text text-transparent">发现未完成的冒险契约</h4>
                  <p className="text-xs text-zinc-400 mt-0.5">上次离开时您还有一局正在进行的游戏，是否继续上次的旅程？</p>
                </div>
              </div>
              <div className="flex gap-2">
                {onImportLegacyWerewolf && (
                  <button
                    onClick={() => {
                      playClickSound();
                      onImportLegacyWerewolf();
                    }}
                    className="px-4 py-2 border border-cyan-400/40 bg-cyan-950/40 text-cyan-100 text-xs font-bold rounded-xl hover:bg-cyan-900/50 transition-all"
                  >
                    导入 V6.1
                  </button>
                )}
                <button
                  onClick={() => {
                    playClickSound();
                    onResumeGame();
                  }}
                  className="px-4 py-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-500 hover:to-indigo-500 text-white text-xs font-bold rounded-xl shadow-lg hover:shadow-purple-500/20 hover:scale-105 active:scale-95 transition-all"
                >
                  继续旧版游戏
                </button>
              </div>
            </div>
          )}

          <div className="grid grid-cols-3 gap-6 align-middle">
            <div
              onClick={() => setLobbySubView("setup_free_chat")}
              className="group relative bg-gradient-to-br from-purple-900/40 via-[var(--elaina-bg-deep)] to-[var(--elaina-bg-surface)] border border-purple-400/30 rounded-3xl p-6 flex flex-col justify-between hover:border-[var(--elaina-primary-light)] hover:shadow-[0_0_32px_var(--elaina-purple-glow)] cursor-pointer transition-all duration-500 overflow-hidden transform hover:-translate-y-2"
            >
              <div className="absolute inset-0 bg-gradient-to-t from-[var(--elaina-purple-glow)]/20 to-transparent opacity-0 group-hover:opacity-100 transition-opacity duration-500" />
              <div className="text-5xl mb-4 group-hover:scale-110 transition-transform relative z-10 drop-shadow-[0_0_12px_rgba(168,85,247,0.8)] text-center">💬</div>
              <div className="relative z-10">
                <h4 className="text-lg font-bold text-purple-200 mb-2 font-serif text-center">自由多人群聊</h4>
                <p className="text-xs text-[var(--elaina-text-muted)] leading-relaxed text-center">
                  自选群聊人数与成员，拉入世界书中新召唤或预设的魔女，展开极高沉浸的多人实时会话。
                </p>
              </div>
              <div className="mt-6 text-xs font-semibold text-[var(--elaina-primary-light)] group-hover:translate-x-1 transition-transform relative z-10 text-center">
                配置并开启群聊 →
              </div>
            </div>

            <div
              onClick={() => setLobbySubView("setup_trpg")}
              className="group relative bg-gradient-to-br from-amber-900/40 via-[var(--elaina-bg-deep)] to-[var(--elaina-bg-surface)] border border-amber-400/30 rounded-3xl p-6 flex flex-col justify-between hover:border-[var(--elaina-gold)] hover:shadow-[0_0_32px_var(--elaina-gold-glow)] cursor-pointer transition-all duration-500 overflow-hidden transform hover:-translate-y-2"
            >
              <div className="absolute inset-0 bg-gradient-to-t from-[var(--elaina-gold-glow)]/20 to-transparent opacity-0 group-hover:opacity-100 transition-opacity duration-500" />
              <div className="text-5xl mb-4 group-hover:scale-110 transition-transform relative z-10 drop-shadow-[0_0_12px_rgba(245,158,11,0.8)] text-center">🐉</div>
              <div className="relative z-10">
                <h4 className="text-lg font-bold text-amber-200 mb-2 font-serif text-center">冒险跑团 (TRPG)</h4>
                <p className="text-xs text-[var(--elaina-text-muted)] leading-relaxed text-center">
                  进入荆棘遗迹权威模组。检定、生命、理智、物品、目标与结局均由 Rust 规则运行时裁决。
                </p>
              </div>
              <div className="mt-6 text-xs font-semibold text-[var(--elaina-gold)] group-hover:translate-x-1 transition-transform relative z-10 text-center">
                查看模组并开始远征 →
              </div>
            </div>

            <div
              onClick={() => setLobbySubView("setup_werewolf")}
              className="group relative bg-gradient-to-br from-rose-900/40 via-[var(--elaina-bg-deep)] to-[var(--elaina-bg-surface)] border border-rose-400/30 rounded-3xl p-6 flex flex-col justify-between hover:border-rose-400 hover:shadow-[0_0_32px_var(--elaina-rose-glow)] cursor-pointer transition-all duration-500 overflow-hidden transform hover:-translate-y-2"
            >
              <div className="absolute inset-0 bg-gradient-to-t from-[var(--elaina-rose-glow)]/20 to-transparent opacity-0 group-hover:opacity-100 transition-opacity duration-500" />
              <div className="text-5xl mb-4 group-hover:scale-110 transition-transform relative z-10 drop-shadow-[0_0_12px_rgba(244,63,94,0.8)] text-center">🐺</div>
              <div className="relative z-10">
                <h4 className="text-lg font-bold text-rose-200 mb-2 font-serif text-center">狼人杀对决</h4>
                <p className="text-xs text-[var(--elaina-text-muted)] leading-relaxed text-center">
                  标准 7 人权威对局，自由分配 AI 角色或一键随机 Roll 选填满席位。夜间密谋查验，白天推理公决。
                </p>
              </div>
              <div className="mt-6 text-xs font-semibold text-rose-300 group-hover:translate-x-1 transition-transform relative z-10 text-center">
                配置并开启对决 →
              </div>
            </div>
          </div>
        </div>
      )}

      {/* SETUP FREE CHAT VIEW */}
      {lobbySubView === "setup_free_chat" && (
        <div className="flex-1 overflow-y-auto p-8 max-w-[800px] w-full mx-auto space-y-6">
          <div className="flex items-center justify-between border-b border-white/10 pb-4">
            <div>
              <h4 className="text-xl font-bold text-purple-200">💬 自由多人群聊配置</h4>
              <p className="text-xs text-zinc-400 mt-1">选择拉入群聊房间的 AI 伴侣成员。</p>
            </div>
            <button
              onClick={() => setLobbySubView("modes")}
              className="px-3 py-1.5 text-xs bg-white/5 border border-white/10 rounded-lg hover:bg-white/10 text-zinc-300"
            >
              返回选择模式
            </button>
          </div>

          <div className="space-y-3">
            <div className="flex justify-between items-center">
              <label className="text-sm font-bold text-zinc-300">
                选择群聊成员 (伊蕾娜为默认群主，可添加任意数量角色，已选 {chatSelectedAgents.length} 位)：
              </label>
              <button
                onClick={() => {
                  const available = Object.keys(characterPool).filter(
                    (id) => id !== "gm" && id !== "user" && id !== "elaina"
                  );
                  const count = Math.floor(Math.random() * available.length) + 1;
                  const shuffled = shuffleArray(available);
                  setChatSelectedAgents(["elaina", ...shuffled.slice(0, count)]);
                  playClickSound();
                }}
                className="px-3 py-1 bg-purple-600/30 border border-purple-500/30 rounded-lg text-xs hover:bg-purple-600/50 text-purple-200"
              >
                🎲 随机 Roll 群友
              </button>
            </div>

            <div className="grid grid-cols-4 gap-3">
              {Object.values(characterPool).map((char) => {
                if (char.id === "gm") return null;
                const isElaina = char.id === "elaina";
                const isSelected = chatSelectedAgents.includes(char.id);
                return (
                  <div
                    key={char.id}
                    onClick={() => {
                      if (isElaina) return;
                      if (isSelected) {
                        setChatSelectedAgents(chatSelectedAgents.filter((id) => id !== char.id));
                      } else {
                        setChatSelectedAgents([...chatSelectedAgents, char.id]);
                      }
                    }}
                    className={`p-3 rounded-xl border flex flex-col items-center gap-2 cursor-pointer transition-all ${
                      isSelected
                        ? "bg-purple-950/20 border-purple-500/50 shadow-[0_4px_16px_rgba(168,85,247,0.15)] animate-pulse"
                        : "bg-white/5 border-white/10 hover:bg-white/10 text-zinc-400"
                    } ${isElaina ? "opacity-90 border-purple-500/70 cursor-default" : ""}`}
                  >
                    <div className="text-2xl">{char.emoji}</div>
                    <div className="text-xs font-bold truncate max-w-full text-zinc-200">
                      {char.name.split(" ")[0]} {isElaina && "👑"}
                    </div>
                    <div className="text-[9px] text-zinc-500 text-center truncate max-w-full">
                      {char.personality.split(",")[0]}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          <div className="pt-4 border-t border-white/10 flex justify-end">
            <button
              onClick={() => onStartGame("free_chat", chatSelectedAgents)}
              className="px-6 py-2.5 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-500 hover:to-indigo-500 text-white rounded-xl text-sm font-bold shadow-[0_4px_12px_rgba(168,85,247,0.3)] transition-all"
            >
              🚀 开启自由群聊
            </button>
          </div>
        </div>
      )}

      {/* SETUP TRPG VIEW */}
      {lobbySubView === "setup_trpg" && (
        <div className="flex-1 overflow-y-auto p-8 max-w-[900px] w-full mx-auto space-y-6">
          <div className="flex items-center justify-between border-b border-white/10 pb-4">
            <div>
              <div className="text-[10px] font-bold uppercase tracking-[0.28em] text-amber-300/60">
                V6.2 Authoritative TRPG
              </div>
              <h4 className="mt-1 text-2xl font-bold text-amber-100">荆棘遗迹：封印远征</h4>
              <p className="mt-1 text-xs text-zinc-400">完整单人权威模组。你的选择触发检定，结果由 Stardust 记录并可确定性回放。</p>
            </div>
            <button
              onClick={() => setLobbySubView("modes")}
              className="px-3 py-1.5 text-xs bg-white/5 border border-white/10 rounded-lg hover:bg-white/10 text-zinc-300"
            >
              返回选择模式
            </button>
          </div>

          <div className="overflow-hidden rounded-3xl border border-amber-300/20 bg-[radial-gradient(circle_at_top_right,rgba(245,158,11,0.16),transparent_38%),linear-gradient(145deg,rgba(69,26,3,0.58),rgba(15,10,20,0.92))] p-6 shadow-[0_20px_60px_rgba(0,0,0,0.28)]">
            <div className="grid gap-6 md:grid-cols-[minmax(0,1.35fr)_minmax(240px,0.65fr)]">
              <div>
                <div className="text-xs font-bold text-amber-200">远征简报</div>
                <p className="mt-3 text-sm leading-7 text-zinc-300">
                  失落的荆棘遗迹正在泄露不稳定的魔力。你需要调查封印之门，选择破门方式，
                  并在内殿直面荆棘守卫。生命或理智耗尽都会令远征失败；你也可以随时撤退。
                </p>
                <div className="mt-5 grid gap-3 sm:grid-cols-3">
                  {[
                    ["调查", "寻找门扉线索并完成洞察检定"],
                    ["突破", "以奥术或力量开启遗迹封印"],
                    ["决战", "用攻击或结界处理荆棘守卫"],
                  ].map(([title, detail]) => (
                    <div key={title} className="rounded-2xl border border-white/10 bg-black/20 p-3">
                      <div className="text-xs font-bold text-amber-100">{title}</div>
                      <div className="mt-1 text-[10px] leading-5 text-zinc-500">{detail}</div>
                    </div>
                  ))}
                </div>
              </div>
              <div className="rounded-2xl border border-white/10 bg-black/25 p-4">
                <div className="text-[10px] font-bold uppercase tracking-[0.22em] text-zinc-500">Authority Contract</div>
                <div className="mt-3 space-y-3 text-xs text-zinc-300">
                  <div className="flex items-center justify-between border-b border-white/10 pb-2">
                    <span>参与者</span>
                    <span className="font-bold text-white">旅行者</span>
                  </div>
                  <div className="flex items-center justify-between border-b border-white/10 pb-2">
                    <span>规则裁决</span>
                    <span className="font-bold text-amber-200">Rust 权威运行时</span>
                  </div>
                  <div className="flex items-center justify-between border-b border-white/10 pb-2">
                    <span>随机结果</span>
                    <span className="font-bold text-amber-200">Stardust 已提交检定</span>
                  </div>
                  <div className="flex items-center justify-between">
                    <span>AI 同伴 / KP</span>
                    <span className="font-bold text-zinc-400">本切片未接入</span>
                  </div>
                </div>
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-4 border-t border-white/10 pt-4">
            <p className="max-w-xl text-[11px] leading-5 text-zinc-500">
              新远征将创建独立的权威 Activity。旧版 TRPG 存档仍可从大厅上方的兼容入口继续，不会被覆盖。
            </p>
            <button
              onClick={() => {
                playClickSound();
                onStartAuthoritativeTrpg?.();
              }}
              disabled={!onStartAuthoritativeTrpg}
              className="rounded-xl bg-gradient-to-r from-amber-600 to-orange-600 px-6 py-3 text-sm font-bold text-white shadow-[0_4px_18px_rgba(245,158,11,0.3)] transition hover:from-amber-500 hover:to-orange-500 disabled:cursor-not-allowed disabled:opacity-40"
            >
              创建权威远征
            </button>
          </div>
        </div>
      )}

      {/* SETUP WEREWOLF VIEW */}
      {lobbySubView === "setup_werewolf" && (
        <div className="flex-1 overflow-y-auto p-8 max-w-[800px] w-full mx-auto space-y-6">
          <div className="flex items-center justify-between border-b border-white/10 pb-4">
            <div>
              <h4 className="text-xl font-bold text-rose-200">🐺 狼人杀对局配置</h4>
              <p className="text-xs text-zinc-400 mt-1">设置游戏人数并选择参与角色，或一键随机 Roll 角色。</p>
            </div>
            <button
              onClick={() => setLobbySubView("modes")}
              className="px-3 py-1.5 text-xs bg-white/5 border border-white/10 rounded-lg hover:bg-white/10 text-zinc-300"
            >
              返回选择模式
            </button>
          </div>

          <div className="space-y-3">
            <label className="text-sm font-bold text-zinc-300 block">对局总人数 (含玩家)：</label>
            <div className="flex gap-3">
              {[7].map((count) => (
                <button
                  key={count}
                  onClick={() => {
                    setWwPlayerCount(count);
                    const available = Object.keys(characterPool).filter(
                      (id) => id !== "gm" && id !== "user"
                    );
                    setWwSelectedAgents(available.slice(0, count - 1));
                  }}
                  className={`px-4 py-2 rounded-xl text-sm font-bold border transition-all ${
                    wwPlayerCount === count
                      ? "bg-rose-500/20 border-rose-500 text-rose-200 shadow-[0_0_12px_rgba(244,63,94,0.3)] animate-pulse"
                      : "bg-white/5 border-white/10 text-zinc-400 hover:bg-white/10"
                  }`}
                >
                  {count} 人局
                </button>
              ))}
            </div>
            <p className="text-[11px] text-zinc-500">
              {wwPlayerCount === 7 && "规则：2 狼人, 1 预言家, 1 女巫, 1 猎人, 1 守卫, 1 村民 （屠边局：狼人杀光村民或神职获胜）"}
            </p>
          </div>

          <div className="space-y-3">
            <label className="text-sm font-bold text-zinc-300 block">选择你的身份角色：</label>
            <div className="flex gap-3 flex-wrap">
              {[
                { id: "random", label: "随机分配 🎲", color: "border-purple-500 text-purple-200 bg-purple-500/10" },
                { id: "seer", label: "预言家 🔮", color: "border-blue-500 text-blue-200 bg-blue-500/10" },
                { id: "wolf", label: "狼人 🐺", color: "border-rose-500 text-rose-200 bg-rose-500/10" },
                { id: "witch", label: "女巫 🧪", color: "border-fuchsia-400 text-fuchsia-200 bg-fuchsia-500/10" },
                { id: "hunter", label: "猎人 🎯", color: "border-amber-500 text-amber-200 bg-amber-500/10", hideIfMinCount: 6 },
                { id: "guard", label: "守卫 🛡️", color: "border-emerald-500 text-emerald-200 bg-emerald-500/10", hideIfMinCount: 7 },
                { id: "villager", label: "村民 🛡️", color: "border-emerald-500 text-emerald-200 bg-emerald-500/10" },
              ].filter((role) => !role.hideIfMinCount || wwPlayerCount >= role.hideIfMinCount)
               .map((role) => (
                <button
                  key={role.id}
                  onClick={() => {
                    setWwPlayerRoleChoice(role.id);
                    playClickSound();
                  }}
                  className={`px-4 py-2 rounded-xl text-xs font-bold border transition-all ${
                    wwPlayerRoleChoice === role.id
                      ? `${role.color} shadow-[0_0_12px_rgba(255,255,255,0.15)]`
                      : "bg-white/5 border-white/10 text-zinc-400 hover:bg-white/10"
                  }`}
                >
                  {role.label}
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-3">
            <div className="flex justify-between items-center">
              <label className="text-sm font-bold text-zinc-300">
                选择参与的角色 (需要勾选 {wwPlayerCount - 1} 位 AI 伴侣，已选 {wwSelectedAgents.length} 位)：
              </label>
              <button
                onClick={() => {
                  const available = Object.keys(characterPool).filter(
                    (id) => id !== "gm" && id !== "user"
                  );
                  const shuffled = shuffleArray(available);
                  setWwSelectedAgents(shuffled.slice(0, wwPlayerCount - 1));
                  playClickSound();
                }}
                className="px-3 py-1 bg-purple-600/30 border border-purple-500/30 rounded-lg text-xs hover:bg-purple-600/50 text-purple-200"
              >
                🎲 随机 Roll 角色
              </button>
            </div>

            <div className="grid grid-cols-4 gap-3">
              {Object.values(characterPool).map((char) => {
                if (char.id === "gm") return null;
                const isSelected = wwSelectedAgents.includes(char.id);
                return (
                  <div
                    key={char.id}
                    onClick={() => {
                      if (isSelected) {
                        setWwSelectedAgents(wwSelectedAgents.filter((id) => id !== char.id));
                      } else {
                        if (wwSelectedAgents.length < wwPlayerCount - 1) {
                          setWwSelectedAgents([...wwSelectedAgents, char.id]);
                        }
                      }
                    }}
                    className={`p-3 rounded-xl border flex flex-col items-center gap-2 cursor-pointer transition-all ${
                      isSelected
                        ? "bg-rose-950/20 border-rose-500/50 shadow-[0_4px_16px_rgba(244,63,94,0.15)] animate-pulse"
                        : "bg-white/5 border-white/10 hover:bg-white/10 text-zinc-400"
                    }`}
                  >
                    <div className="text-2xl">{char.emoji}</div>
                    <div className="text-xs font-bold truncate max-w-full text-zinc-200">
                      {char.name.split(" ")[0]}
                    </div>
                    <div className="text-[9px] text-zinc-500 text-center truncate max-w-full">
                      {char.personality.split(",")[0]}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          <div className="pt-4 border-t border-white/10 flex flex-wrap items-center justify-between gap-3">
            <p className="text-[11px] text-zinc-500">
              新狼人杀对局由 V6.1 Rust 权威规则接管；旧版存档仍可在大厅继续或迁移。
            </p>
            {onStartAuthoritativeWerewolf && (
              <button
                onClick={() => {
                  playClickSound();
                  onStartAuthoritativeWerewolf(wwPlayerRoleChoice);
                }}
                disabled={wwPlayerCount !== 7}
                className="px-6 py-2.5 border border-cyan-400/40 bg-cyan-950/40 hover:bg-cyan-900/60 disabled:opacity-40 disabled:cursor-not-allowed text-cyan-100 rounded-xl text-sm font-bold transition-all"
                title="V6.1 权威规则固定为标准 7 人局；随机身份由 Rust 后端分配"
              >
                开始 V6.1 权威 7 人局
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
