import { isDismissKey } from "../Service/companionKeys";
import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { commandBus } from "../Service/commandBus";
import activityProtocol from "../Service/activityProtocol";
import { DEFAULT_STARDUST_SESSION_ID } from "../Service/conversationSession";
import StardustConversation from "./StardustConversation";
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

interface DialogueHistoryMessage {
  id?: string;
  sender: string;
  zhText: string;
  jaText: string;
  timestamp: string;
}

type PlatformView = "memories" | "history" | "conversation" | "activities" | "stardust";

const WEREWOLF_ROLES = [
  ["random", "随机分配 🎲"],
  ["seer", "预言家 🔮"],
  ["wolf", "狼人 🐺"],
  ["witch", "女巫 🧪"],
  ["hunter", "猎人 🎯"],
  ["guard", "守卫 🛡️"],
  ["villager", "村民 🧑‍🌾"],
] as const;

const normalizeHistory = (rows: unknown[]): DialogueHistoryMessage[] => rows.flatMap((row) => {
  if (!row || typeof row !== "object") return [];
  const value = row as Record<string, unknown>;
  const sender = typeof value.sender === "string" ? value.sender : "";
  const zhText = typeof value.zh_text === "string" ? value.zh_text : "";
  const timestamp = typeof value.timestamp === "string" ? value.timestamp : "";
  if (!sender || !timestamp) return [];
  return [{
    id: typeof value.id === "string" ? value.id : undefined,
    sender,
    zhText,
    jaText: typeof value.ja_text === "string" ? value.ja_text : "",
    timestamp,
  }];
});

const viewHeading = (view: PlatformView) => {
  switch (view) {
    case "history": return ["星屑之忆 · 日常回忆", "翻阅与旅伴相处时留下的日常记录"];
    case "conversation": return ["星屑之忆 · 演绎篇章", "在专用时间线中继续角色扮演旅程"];
    case "activities": return ["星辰之屑 · 权威活动", "规则、身份与随机由 Rust 运行时裁决"];
    case "stardust": return ["星辰之屑 · 进行中的活动", "查看投影并提交合法行动"];
    default: return ["星屑之忆", "日常回忆、演绎篇章与权威活动各自保持清晰边界"];
  }
};

export default function DialoguePlatform({ actions, model }: Props) {
  const [view, setView] = useState<PlatformView>("memories");
  const [historyMessages, setHistoryMessages] = useState<DialogueHistoryMessage[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [selectedRole, setSelectedRole] = useState("random");
  const [stardustInstanceId, setStardustInstanceId] = useState<string | null>(null);
  const [stardustCartridgeId, setStardustCartridgeId] = useState<string | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const [stardustBusy, setStardustBusy] = useState(false);
  const stardustBusyRef = useRef(false);
  const stardustNavigationLocked = view === "conversation" && stardustBusy;
  const handleStardustBusyChange = useCallback((busy: boolean) => {
    stardustBusyRef.current = busy;
    setStardustBusy(busy);
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void getCurrentWebviewWindow().onCloseRequested((event) => {
      if (!stardustBusyRef.current) return;
      event.preventDefault();
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlisten = cleanup;
    }).catch((error) => {
      if (!disposed) console.warn("Stardust Memories: failed to register close guard:", error);
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!model.show) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (!isDismissKey(event)) return;
      event.preventDefault();
      if (stardustNavigationLocked) {
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      if (view === "memories") actions.onClose();
      else if (view === "stardust") setView("activities");
      else setView("memories");
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [actions.onClose, model.show, stardustNavigationLocked, view]);

  useEffect(() => {
    if (!model.show || view !== "history") return;
    let active = true;
    setHistoryLoading(true);
    void commandBus.getDialogueHistory(100)
      .then((history) => {
        if (active) setHistoryMessages(normalizeHistory([...history].reverse()));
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

  const [title, subtitle] = viewHeading(view);
  const stardustRenderer = stardustCartridgeId?.startsWith("stardust.werewolf")
    ? WerewolfActivityRenderer
    : stardustCartridgeId === "stardust.trpg.thorn_ruins"
      ? ThornRuinsActivityRenderer
      : undefined;
  const returnFromCurrentView = () => {
    if (stardustNavigationLocked) return;
    setView(view === "stardust" ? "activities" : "memories");
  };
  const closePlatform = () => {
    if (stardustNavigationLocked) return;
    actions.onClose();
  };

  return (
    <div
      data-conversation-navigation-locked={stardustNavigationLocked ? "true" : undefined}
      className="flex h-full w-full flex-col overflow-hidden rounded-[32px] border border-[var(--elaina-border-glass)] bg-[#08050f] font-sans text-[var(--elaina-text-main)] shadow-[0_16px_64px_rgba(0,0,0,0.7),inset_0_0_20px_rgba(196,168,245,0.05)] pointer-events-auto"
    >
      <header className="flex items-center justify-between gap-5 border-b border-white/10 bg-[#120a20] px-6 py-4 select-none" data-tauri-drag-region>
        <div className="min-w-0" data-tauri-drag-region>
          <h3 className="truncate text-lg font-bold text-purple-100" data-tauri-drag-region>{title}</h3>
          <p className="mt-1 truncate text-xs text-zinc-500" data-tauri-drag-region>{subtitle}</p>
        </div>
        <div className="flex shrink-0 items-center gap-2" data-no-drag>
          {view !== "memories" && (
            <button
              type="button"
              data-conversation-navigation="back"
              disabled={stardustNavigationLocked}
              onClick={returnFromCurrentView}
              title={stardustNavigationLocked ? "请等待当前演绎回合结束" : undefined}
              className="rounded-xl border border-white/10 px-3 py-1.5 text-xs text-zinc-300 transition-colors hover:bg-white/10 disabled:cursor-not-allowed disabled:opacity-35"
            >
              ↩ {view === "stardust" ? "返回活动" : "返回星屑之忆"}
            </button>
          )}
          <button
            type="button"
            data-conversation-navigation="close"
            disabled={stardustNavigationLocked}
            onClick={closePlatform}
            aria-label={stardustNavigationLocked ? "当前演绎回合结束后可关闭星屑之忆" : "关闭星屑之忆"}
            title={stardustNavigationLocked ? "请等待当前演绎回合结束" : undefined}
            className="px-2 text-2xl leading-none text-zinc-500 transition-colors hover:text-rose-300 disabled:cursor-not-allowed disabled:opacity-35"
          >
            ×
          </button>
        </div>
      </header>

      {view === "memories" && (
        <main className="min-h-0 flex-1 overflow-y-auto bg-[radial-gradient(circle_at_top,rgba(124,58,237,0.12),transparent_38%)] p-8">
          <div className="mx-auto grid max-w-5xl gap-5 lg:grid-cols-2">
            <button
              type="button"
              onClick={() => setView("conversation")}
              className="group min-h-56 rounded-3xl border border-violet-300/20 bg-gradient-to-br from-violet-950/55 to-black/30 p-7 text-left transition hover:-translate-y-0.5 hover:border-violet-300/35 hover:shadow-[0_18px_50px_rgba(91,33,182,0.18)]"
            >
              <div className="text-3xl">✦</div>
              <h4 className="mt-5 font-serif text-xl font-bold text-violet-100">演绎篇章</h4>
              <p className="mt-3 max-w-xl text-sm leading-7 text-zinc-400">
                在完整的角色扮演时间线中继续旅程。场景旁白、角色台词、动作和分支各自呈现，不再挤进桌面输入气泡。
              </p>
              <div className="mt-5 text-xs font-semibold text-violet-300/70 group-hover:text-violet-200">进入专用 Stardust 对话 →</div>
            </button>

            <button
              type="button"
              onClick={() => setView("history")}
              className="group min-h-56 rounded-3xl border border-sky-300/15 bg-gradient-to-br from-sky-950/35 to-black/30 p-7 text-left transition hover:-translate-y-0.5 hover:border-sky-300/30"
            >
              <div className="text-3xl">☾</div>
              <h4 className="mt-5 font-serif text-xl font-bold text-sky-100">日常回忆</h4>
              <p className="mt-3 text-sm leading-7 text-zinc-400">
                回看与伊蕾娜日常相处的持久记录。这里保持只读，不与角色扮演场景或分支混合。
              </p>
              <div className="mt-5 text-xs font-semibold text-sky-300/65 group-hover:text-sky-200">翻阅日常记录 →</div>
            </button>

            <button
              type="button"
              onClick={() => setView("activities")}
              className="group rounded-3xl border border-amber-300/15 bg-gradient-to-r from-amber-950/30 to-black/30 p-6 text-left transition hover:border-amber-300/30 lg:col-span-2"
            >
              <div className="flex items-center gap-5">
                <div className="text-3xl">✧</div>
                <div>
                  <h4 className="font-serif text-lg font-bold text-amber-100">星辰之屑 · 权威活动</h4>
                  <p className="mt-2 text-sm leading-6 text-zinc-500">进入荆棘遗迹或狼人杀。活动规则状态与连续 Stardust 篇章彼此独立。</p>
                </div>
              </div>
            </button>
          </div>
        </main>
      )}

      {view === "history" && (
        <main className="min-h-0 flex-1 overflow-y-auto p-6">
          {historyLoading ? (
            <div className="py-20 text-center text-zinc-500 animate-pulse">正在唤醒记忆…</div>
          ) : historyMessages.length === 0 ? (
            <div className="py-20 text-center text-zinc-500">这里还没有日常对话记录。</div>
          ) : (
            <div className="mx-auto max-w-4xl space-y-4">
              {historyMessages.map((message, index) => {
                const isElaina = message.sender === "elaina";
                return (
                  <article key={message.id ?? index} className={`flex flex-col ${isElaina ? "items-start" : "items-end"}`}>
                    <div className="mb-1 text-[11px] text-zinc-600">
                      {isElaina ? "灰之魔女 伊蕾娜" : "旅行者"} · {new Date(message.timestamp).toLocaleString()}
                    </div>
                    <div className={`max-w-[85%] rounded-xl border p-4 ${isElaina ? "border-purple-500/20 bg-purple-950/20" : "border-white/10 bg-white/5"}`}>
                      <div className="whitespace-pre-wrap text-sm leading-7 text-zinc-100">{message.zhText}</div>
                      {isElaina && message.jaText && (
                        <div className="mt-2 border-t border-purple-500/10 pt-2 text-xs text-zinc-500">{message.jaText}</div>
                      )}
                    </div>
                  </article>
                );
              })}
            </div>
          )}
        </main>
      )}

      {view === "conversation" && (
        <main className="min-h-0 flex-1 overflow-hidden">
          <StardustConversation
            sessionId={DEFAULT_STARDUST_SESSION_ID}
            onBusyChange={handleStardustBusyChange}
          />
        </main>
      )}

      {view === "activities" && (
        <main className="min-h-0 flex-1 overflow-y-auto p-8">
          {launchError && (
            <div className="mb-5 rounded-xl border border-rose-400/30 bg-rose-950/30 px-4 py-3 text-xs text-rose-200">
              活动创建失败：{launchError}
            </div>
          )}
          <div className="grid gap-6 lg:grid-cols-2">
            <section className="rounded-3xl border border-amber-300/20 bg-gradient-to-br from-amber-950/50 to-black/30 p-6">
              <div className="text-4xl">🐉</div>
              <h4 className="mt-4 text-xl font-bold text-amber-100">荆棘遗迹 TRPG</h4>
              <p className="mt-3 text-sm leading-7 text-zinc-400">调查、检定、生命、理智、物品与结局全部由 Stardust 权威状态机维护。</p>
              <button type="button" onClick={() => void startActivity("stardust.trpg.thorn_ruins")} className="mt-6 rounded-xl bg-amber-600 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-500">
                创建远征
              </button>
            </section>

            <section className="rounded-3xl border border-rose-300/20 bg-gradient-to-br from-rose-950/50 to-black/30 p-6">
              <div className="text-4xl">🐺</div>
              <h4 className="mt-4 text-xl font-bold text-rose-100">标准 7 人狼人杀</h4>
              <p className="mt-3 text-sm leading-7 text-zinc-400">隐藏身份、夜间行动、白天投票与胜负判定均在 Rust 后端执行。</p>
              <div className="mt-4 flex flex-wrap gap-2">
                {WEREWOLF_ROLES.map(([role, label]) => (
                  <button
                    key={role}
                    type="button"
                    onClick={() => setSelectedRole(role)}
                    className={`rounded-lg border px-3 py-1.5 text-xs ${selectedRole === role ? "border-rose-400 bg-rose-500/20 text-rose-100" : "border-white/10 text-zinc-400 hover:bg-white/5"}`}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <button type="button" onClick={() => void startActivity(`stardust.werewolf.standard7.${selectedRole}`)} className="mt-6 rounded-xl bg-rose-600 px-5 py-2.5 text-sm font-bold text-white hover:bg-rose-500">
                创建对局
              </button>
            </section>
          </div>
        </main>
      )}

      {view === "stardust" && stardustInstanceId && (
        <main className="min-h-0 flex-1 overflow-hidden p-4">
          <StardustActivityPanel instanceId={stardustInstanceId} participantId="user" renderer={stardustRenderer} />
        </main>
      )}
    </div>
  );
}
