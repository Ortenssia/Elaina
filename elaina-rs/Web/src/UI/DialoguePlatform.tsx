import { useEffect, useState } from "react";
import { commandBus } from "../Service/commandBus";
import activityProtocol from "../Service/activityProtocol";
import StardustActivityPanel from "./StardustActivityPanel";
import ThornRuinsActivityRenderer from "./ThornRuinsActivityRenderer";
import WerewolfActivityRenderer from "./WerewolfActivityRenderer";

export interface DialoguePlatformModel {
  show: boolean;
}

export interface DialoguePlatformActions {
  onClose: () => void;
}

interface Props {
  actions: DialoguePlatformActions;
  model: DialoguePlatformModel;
}

type PlatformView = "lobby" | "history" | "stardust";

const WEREWOLF_ROLES = [
  ["random", "随机分配 🎲"],
  ["seer", "预言家 🔮"],
  ["wolf", "狼人 🐺"],
  ["witch", "女巫 🧪"],
  ["hunter", "猎人 🎯"],
  ["guard", "守卫 🛡️"],
  ["villager", "村民 🧑‍🌾"],
] as const;

export default function DialoguePlatform({ actions, model }: Props) {
  const [view, setView] = useState<PlatformView>("lobby");
  const [historyMessages, setHistoryMessages] = useState<any[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [selectedRole, setSelectedRole] = useState("random");
  const [stardustInstanceId, setStardustInstanceId] = useState<string | null>(null);
  const [stardustCartridgeId, setStardustCartridgeId] = useState<string | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);

  useEffect(() => {
    if (!model.show) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (view === "lobby") actions.onClose();
      else setView("lobby");
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [actions, model.show, view]);

  useEffect(() => {
    if (!model.show || view !== "history") return;
    let active = true;
    setHistoryLoading(true);
    void commandBus.getDialogueHistory(100)
      .then((history) => {
        if (active) setHistoryMessages([...history].reverse());
      })
      .catch((error) => {
        console.error("Failed to load dialogue history:", error);
        if (active) setHistoryMessages([]);
      })
      .finally(() => {
        if (active) setHistoryLoading(false);
      });
    return () => {
      active = false;
    };
  }, [model.show, view]);

  const startActivity = async (cartridgeId: string) => {
    setLaunchError(null);
    const instanceId = `stardust_${Date.now()}`;
    try {
      const created = await activityProtocol.createActivity(instanceId, cartridgeId);
      setStardustInstanceId(created.id);
      setStardustCartridgeId(created.cartridge_id);
      setView("stardust");
    } catch (error) {
      console.error("Failed to create Stardust Activity:", error);
      setLaunchError(String(error));
    }
  };

  if (!model.show) return null;

  const stardustRenderer = stardustCartridgeId?.startsWith("stardust.werewolf")
    ? WerewolfActivityRenderer
    : stardustCartridgeId === "stardust.trpg.thorn_ruins"
      ? ThornRuinsActivityRenderer
      : undefined;

  return (
    <div className="w-full h-full border border-[var(--elaina-border-glass)] rounded-[32px] shadow-[0_16px_64px_rgba(0,0,0,0.7),inset_0_0_20px_rgba(196,168,245,0.05)] flex flex-col z-30 pointer-events-auto text-[var(--elaina-text-main)] font-sans overflow-hidden bg-[#08050f]">
      <div className="flex justify-between items-center border-b border-white/10 px-6 py-4 bg-[#120a20] cursor-move select-none" data-tauri-drag-region>
        <div data-tauri-drag-region>
          <h3 className="text-lg font-bold text-purple-100" data-tauri-drag-region>
            {view === "history" ? "星屑之忆" : view === "stardust" ? "星辰之屑 · 权威对局" : "星辰之屑"}
          </h3>
          <p className="text-xs text-zinc-500 mt-1" data-tauri-drag-region>
            {view === "history"
              ? "翻阅主对话的持久记录"
              : view === "stardust"
                ? "规则、身份、随机与行动均由 Rust 运行时裁决"
                : "只保留 Stardust 权威活动；连续 RP 由主对话的 RP 模式承载"}
          </p>
        </div>
        <div className="flex items-center gap-2" data-no-drag>
          {view === "lobby" ? (
            <button onClick={() => setView("history")} className="px-3 py-1.5 text-xs rounded-xl border border-purple-400/30 text-purple-200 hover:bg-purple-950/50">
              📖 往昔记录
            </button>
          ) : (
            <button onClick={() => setView("lobby")} className="px-3 py-1.5 text-xs rounded-xl border border-white/10 text-zinc-300 hover:bg-white/10">
              ↩ 返回大厅
            </button>
          )}
          <button onClick={actions.onClose} className="px-2 text-2xl text-zinc-500 hover:text-rose-300">×</button>
        </div>
      </div>

      {view === "lobby" && (
        <div className="flex-1 overflow-y-auto p-8">
          {launchError && (
            <div className="mb-5 rounded-xl border border-rose-400/30 bg-rose-950/30 px-4 py-3 text-xs text-rose-200">
              对局创建失败：{launchError}
            </div>
          )}
          <div className="grid gap-6 lg:grid-cols-2">
            <section className="rounded-3xl border border-amber-300/20 bg-gradient-to-br from-amber-950/50 to-black/30 p-6">
              <div className="text-4xl">🐉</div>
              <h4 className="mt-4 text-xl font-bold text-amber-100">荆棘遗迹 TRPG</h4>
              <p className="mt-3 text-sm leading-7 text-zinc-400">
                调查、检定、生命、理智、物品与结局全部由 Stardust 权威状态机维护。
              </p>
              <button
                onClick={() => void startActivity("stardust.trpg.thorn_ruins")}
                className="mt-6 rounded-xl bg-amber-600 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-500"
              >
                创建远征
              </button>
            </section>

            <section className="rounded-3xl border border-rose-300/20 bg-gradient-to-br from-rose-950/50 to-black/30 p-6">
              <div className="text-4xl">🐺</div>
              <h4 className="mt-4 text-xl font-bold text-rose-100">标准 7 人狼人杀</h4>
              <p className="mt-3 text-sm leading-7 text-zinc-400">
                隐藏身份、夜间行动、白天投票与胜负判定均在 Rust 后端执行。
              </p>
              <div className="mt-4 flex flex-wrap gap-2">
                {WEREWOLF_ROLES.map(([role, label]) => (
                  <button
                    key={role}
                    onClick={() => setSelectedRole(role)}
                    className={`rounded-lg border px-3 py-1.5 text-xs ${selectedRole === role ? "border-rose-400 bg-rose-500/20 text-rose-100" : "border-white/10 text-zinc-400 hover:bg-white/5"}`}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <button
                onClick={() => void startActivity(`stardust.werewolf.standard7.${selectedRole}`)}
                className="mt-6 rounded-xl bg-rose-600 px-5 py-2.5 text-sm font-bold text-white hover:bg-rose-500"
              >
                创建对局
              </button>
            </section>
          </div>
        </div>
      )}

      {view === "history" && (
        <div className="flex-1 overflow-y-auto p-6">
          {historyLoading ? (
            <div className="py-20 text-center text-zinc-500 animate-pulse">正在唤醒记忆…</div>
          ) : historyMessages.length === 0 ? (
            <div className="py-20 text-center text-zinc-500">这里还没有对话记录。</div>
          ) : (
            <div className="mx-auto max-w-4xl space-y-4">
              {historyMessages.map((message, index) => {
                const isElaina = message.sender === "elaina";
                return (
                  <div key={message.id ?? index} className={`flex flex-col ${isElaina ? "items-start" : "items-end"}`}>
                    <div className="mb-1 text-[11px] text-zinc-600">
                      {isElaina ? "灰之魔女 伊蕾娜" : "旅行者"} · {new Date(message.timestamp).toLocaleString()}
                    </div>
                    <div className={`max-w-[85%] rounded-xl border p-4 ${isElaina ? "border-purple-500/20 bg-purple-950/20" : "border-white/10 bg-white/5"}`}>
                      <div className="whitespace-pre-wrap text-sm text-zinc-100">{message.zh_text}</div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {view === "stardust" && stardustInstanceId && (
        <div className="flex-1 min-h-0 overflow-hidden p-4">
          <StardustActivityPanel
            instanceId={stardustInstanceId}
            participantId="user"
            renderer={stardustRenderer}
          />
        </div>
      )}
    </div>
  );
}
