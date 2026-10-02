import { isDismissKey } from "../Service/companionKeys";
import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import activityProtocol from "../Service/activityProtocol";
import { DEFAULT_STARDUST_SESSION_ID } from "../Service/conversationSession";
import StardustConversation from "./StardustConversation";
import StardustActivityPanel from "./StardustActivityPanel";
import ThornRuinsActivityRenderer from "./ThornRuinsActivityRenderer";
import WerewolfActivityRenderer from "./WerewolfActivityRenderer";
import StardustGlobalSettings from "./StardustGlobalSettings";
import StardustChatWorkspace from "./StardustChatWorkspace";
import StardustResourceWorkspace, { type StardustResourceWorkspaceMode } from "./StardustResourceWorkspace";
import StardustDrawingWorkspace from "./StardustDrawingWorkspace";
import StardustAgentWorkspace from "./StardustAgentWorkspace";
import StardustCodeWorkspace from "./StardustCodeWorkspace";
import WindowControls from "./WindowControls";

export interface DialoguePlatformModel { show: boolean; }
export interface DialoguePlatformActions { onClose: () => void | Promise<void>; }
interface Props { actions: DialoguePlatformActions; model: DialoguePlatformModel; }
type PlatformArea = "workshop" | "turbulence";
type ToolView = "conversation" | "activities" | "settings" | "chat" | "translation" | "drawing" | "agent" | "code" | StardustResourceWorkspaceMode;
type PlatformView = "home" | PlatformArea | ToolView | "stardust";
const AREAS: { id: PlatformArea; name: string; icon: string; description: string }[] = [
  { id: "workshop", name: "魔女工坊", icon: "✦", description: "聊天、翻译、绘图与创作工具" },
  { id: "turbulence", name: "时空乱流", icon: "☽", description: "角色演绎与游戏，开启新的旅程" },
];
const TOOLS: { id: ToolView; area: PlatformArea; name: string; icon: string; description: string }[] = [
  { id: "chat", area: "workshop", name: "普通聊天", icon: "◌", description: "与模型对话，比较回答，继续你的思考。" },
  { id: "translation", area: "workshop", name: "翻译", icon: "文", description: "选择语言，比较译文，找到合适的表达。" },
  { id: "drawing", area: "workshop", name: "绘图", icon: "▧", description: "描述想象中的画面，生成并收藏作品。" },
  { id: "agent", area: "workshop", name: "Agent 助手", icon: "◇", description: "配置助手与工具，让它协助完成任务。" },
  { id: "code", area: "workshop", name: "Agent Code", icon: "⌘", description: "选择编码插件与项目，开始一段编码工作。" },
  { id: "files", area: "workshop", name: "文件", icon: "▤", description: "导入文档与图片，整理对话所需的资料。" },
  { id: "knowledge", area: "workshop", name: "知识库", icon: "⌕", description: "归集资料，查找相关内容和来源。" },
  { id: "notes", area: "workshop", name: "笔记", icon: "✎", description: "记录想法，编辑并保存你的笔记。" },
  { id: "settings", area: "workshop", name: "全局设置", icon: "⚙", description: "管理模型连接与 Stardust 的默认偏好。" },
  { id: "conversation", area: "turbulence", name: "演绎篇章", icon: "☽", description: "与角色进入场景，续写属于你的故事。" },
  { id: "activities", area: "turbulence", name: "游戏", icon: "✧", description: "探索荆棘遗迹，或加入狼人杀对局。" },
];
const WEREWOLF_ROLES = [["random", "随机分配 🎲"], ["seer", "预言家 🔮"], ["wolf", "狼人 🐺"], ["witch", "女巫 🧪"], ["hunter", "猎人 🎯"], ["guard", "守卫 🛡️"], ["villager", "村民 🧑‍🌾"]] as const;
const areaForView = (view: PlatformView): PlatformArea | null => view === "workshop" || view === "turbulence" ? view : view === "stardust" ? "turbulence" : TOOLS.find((tool) => tool.id === view)?.area ?? null;
const headingForView = (view: PlatformView): [string, string] => {
  const area = AREAS.find((item) => item.id === view), tool = TOOLS.find((item) => item.id === view);
  return area ? [area.name, area.description] : tool ? [tool.name, tool.description] : view === "stardust" ? ["进行中的游戏", "查看进展，提交你的行动"] : ["Stardust", "对话、创作与探索"];
};

export default function DialoguePlatform({ actions, model }: Props) {
  const [view, setView] = useState<PlatformView>("home");
  const [settingsVisited, setSettingsVisited] = useState(false), [resourcesVisited, setResourcesVisited] = useState(false), [drawingVisited, setDrawingVisited] = useState(false);
  const [agentVisited, setAgentVisited] = useState(false), [codeVisited, setCodeVisited] = useState(false), [chatVisited, setChatVisited] = useState(false), [translationVisited, setTranslationVisited] = useState(false);
  const [resourceView, setResourceView] = useState<StardustResourceWorkspaceMode>("files");
  const [selectedRole, setSelectedRole] = useState("random"), [stardustInstanceId, setStardustInstanceId] = useState<string | null>(null), [stardustCartridgeId, setStardustCartridgeId] = useState<string | null>(null), [launchError, setLaunchError] = useState<string | null>(null);
  const [stardustBusy, setStardustBusy] = useState(false);
  const stardustBusyRef = useRef(false);
  const [settingsBusy, setSettingsBusy] = useState(false), settingsBusyRef = useRef(false);
  const [resourcesBusy, setResourcesBusy] = useState(false), resourcesBusyRef = useRef(false);
  const [drawingBusy, setDrawingBusy] = useState(false), drawingBusyRef = useRef(false);
  const [agentBusy, setAgentBusy] = useState(false), agentBusyRef = useRef(false);
  const [codeBusy, setCodeBusy] = useState(false), codeBusyRef = useRef(false);
  const [chatBusy, setChatBusy] = useState(false), chatBusyRef = useRef(false);
  const [translationBusy, setTranslationBusy] = useState(false), translationBusyRef = useRef(false);
  const [closeError, setCloseError] = useState("");
  const stardustNavigationLocked = view === "conversation" && stardustBusy;
  const handleStardustBusyChange = useCallback((busy: boolean) => { stardustBusyRef.current = busy; setStardustBusy(busy); }, []);
  const handleSettingsBusyChange = useCallback((busy: boolean) => { settingsBusyRef.current = busy; setSettingsBusy(busy); }, []);
  const handleResourcesBusyChange = useCallback((busy: boolean) => { resourcesBusyRef.current = busy; setResourcesBusy(busy); }, []);
  const handleDrawingBusyChange = useCallback((busy: boolean) => { drawingBusyRef.current = busy; setDrawingBusy(busy); }, []);
  const handleAgentBusyChange = useCallback((busy: boolean) => { agentBusyRef.current = busy; setAgentBusy(busy); }, []);
  const handleCodeBusyChange = useCallback((busy: boolean) => { codeBusyRef.current = busy; setCodeBusy(busy); }, []);
  const handleChatBusyChange = useCallback((busy: boolean) => { chatBusyRef.current = busy; setChatBusy(busy); }, []);
  const handleTranslationBusyChange = useCallback((busy: boolean) => { translationBusyRef.current = busy; setTranslationBusy(busy); }, []);
  const toolMenu = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    let disposed = false, unlisten: (() => void) | undefined;
    void getCurrentWebviewWindow().onCloseRequested((event) => {
      if (!stardustBusyRef.current && !settingsBusyRef.current && !resourcesBusyRef.current && !drawingBusyRef.current && !agentBusyRef.current && !codeBusyRef.current && !chatBusyRef.current && !translationBusyRef.current) return;
      event.preventDefault();
    }).then((cleanup) => { if (disposed) cleanup(); else unlisten = cleanup; }).catch((error) => { if (!disposed) console.warn("Stardust: failed to register close guard:", error); });
    return () => { disposed = true; unlisten?.(); };
  }, []);
  useEffect(() => {
    if (!model.show) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (!isDismissKey(event)) return;
      event.preventDefault();
      if (stardustNavigationLocked || stardustBusyRef.current || settingsBusyRef.current || resourcesBusyRef.current || drawingBusyRef.current || agentBusyRef.current || codeBusyRef.current || chatBusyRef.current || translationBusyRef.current) { event.preventDefault(); event.stopImmediatePropagation(); return; }
      if (toolMenu.current?.open) { toolMenu.current.open = false; return; }
      if (view === "home") void closePlatform();
      else if (view === "stardust") setView("activities");
      else setView(view === "workshop" || view === "turbulence" ? "home" : areaForView(view) ?? "home");
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [actions.onClose, model.show, stardustNavigationLocked, view]);
  const startActivity = async (cartridgeId: string) => {
    setLaunchError(null);
    try { const created = await activityProtocol.createActivity(`stardust_${Date.now()}`, cartridgeId); setStardustInstanceId(created.id); setStardustCartridgeId(created.cartridge_id); setView("stardust"); }
    catch (error) { setLaunchError(String(error)); }
  };
  const navigate = (next: PlatformView) => {
    if (stardustNavigationLocked || stardustBusyRef.current) return;
    if (next === "settings") setSettingsVisited(true);
    if (next === "drawing") setDrawingVisited(true);
    if (next === "agent") setAgentVisited(true);
    if (next === "code") setCodeVisited(true);
    if (next === "chat") setChatVisited(true);
    if (next === "translation") setTranslationVisited(true);
    if (next === "files" || next === "notes" || next === "knowledge") { setResourcesVisited(true); setResourceView(next); }
    if (toolMenu.current) toolMenu.current.open = false;
    setView(next);
  };
  const closePlatform = async () => {
    if (stardustNavigationLocked) return;
    if (stardustBusyRef.current || settingsBusyRef.current || resourcesBusyRef.current || drawingBusyRef.current || agentBusyRef.current || codeBusyRef.current || chatBusyRef.current || translationBusyRef.current) return;
    setCloseError("");
    try { await actions.onClose(); }
    catch (error) { setCloseError(`关闭窗口失败：${String(error)}`); }
  };
  if (!model.show) return null;
  const [title, subtitle] = headingForView(view), area = areaForView(view);
  const closeLocked = stardustNavigationLocked || stardustBusy || settingsBusy || resourcesBusy || drawingBusy || agentBusy || codeBusy || chatBusy || translationBusy;
  const stardustRenderer = stardustCartridgeId?.startsWith("stardust.werewolf") ? WerewolfActivityRenderer : stardustCartridgeId === "stardust.trpg.thorn_ruins" ? ThornRuinsActivityRenderer : undefined;
  return <div data-stardust-frame data-conversation-navigation-locked={stardustNavigationLocked ? "true" : undefined} className="flex h-full w-full flex-col overflow-hidden rounded-2xl border border-[var(--elaina-border-glass)] bg-[#08050f] font-sans text-[var(--elaina-text-main)] pointer-events-auto">
    <header className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-white/10 bg-[#120a20] px-4 py-3 select-none sm:px-6" data-tauri-drag-region>
      <div className="min-w-0" data-tauri-drag-region><h3 className="truncate text-base font-semibold text-purple-100" data-tauri-drag-region>{view === "home" ? title : `Stardust · ${title}`}</h3><p className="mt-1 truncate text-xs text-zinc-500" data-tauri-drag-region>{subtitle}</p></div>
      <div className="flex shrink-0 items-center gap-2" data-no-drag>
        {view !== "home" && <button type="button" data-conversation-navigation="back" disabled={stardustNavigationLocked} onClick={() => navigate(view === "stardust" ? "activities" : view === "workshop" || view === "turbulence" ? "home" : area ?? "home")} className="rounded-lg border border-white/10 px-3 py-1.5 text-xs text-zinc-300 hover:bg-white/10 disabled:opacity-35">↩ {view === "stardust" ? "返回游戏" : view === "workshop" || view === "turbulence" ? "返回首页" : area === "turbulence" ? "返回时空乱流" : "返回魔女工坊"}</button>}
        <select aria-label="Stardust 分区" value={area ?? "home"} disabled={stardustNavigationLocked} onChange={(event) => navigate(event.target.value as "home" | PlatformArea)} className="max-w-36 rounded-lg border border-white/10 bg-[#120a20] px-2 py-1.5 text-xs text-zinc-300 disabled:opacity-35"><option value="home">Stardust 首页</option>{AREAS.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select>
        <details ref={toolMenu} data-stardust-tool-menu className="relative">
          <summary className="cursor-pointer list-none rounded-lg border border-white/10 px-3 py-1.5 text-xs text-zinc-300">切换工具</summary>
          <nav aria-label="Stardust 工具菜单" className="absolute right-0 top-full z-30 mt-3 max-h-[70vh] w-72 space-y-4 overflow-y-auto rounded-xl border border-white/10 bg-[#120a20] p-4 shadow-xl">
            <button type="button" data-stardust-navigation="home" disabled={stardustNavigationLocked} onClick={() => navigate("home")} className="w-full rounded-lg px-3 py-2 text-left text-xs text-zinc-300 hover:bg-white/5 disabled:opacity-35">Stardust 首页</button>
            {AREAS.map((item) => <section key={item.id} data-stardust-tool-group={item.id}><h4 className="mb-2 text-xs font-medium text-violet-200">{item.name}</h4><div className="grid grid-cols-2 gap-1">{TOOLS.filter((tool) => tool.area === item.id).map((tool) => <button key={tool.id} type="button" data-stardust-navigation={tool.id} disabled={stardustNavigationLocked} aria-current={view === tool.id ? "page" : undefined} onClick={() => navigate(tool.id)} className="rounded-lg px-3 py-2 text-left text-xs text-zinc-300 hover:bg-white/5 disabled:opacity-35">{tool.name}</button>)}</div></section>)}
          </nav>
        </details>
        <WindowControls onQuit={closePlatform} closeDisabled={closeLocked} closeNavigation="close" closeLabel={closeLocked ? "当前操作完成后可关闭 Stardust" : "关闭 Stardust"} closeTitle={closeLocked ? "正在处理操作，请稍候" : "关闭 Stardust"} />
      </div>
    </header>
    {closeError && <p data-stardust-close-error role="status" aria-live="polite" className="shrink-0 border-b border-rose-300/20 px-6 py-2 text-xs text-rose-200">{closeError}</p>}
    <div data-stardust-workspace={view} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {view === "home" && <main className="flex min-h-0 flex-1 flex-col items-center justify-center overflow-y-auto bg-[radial-gradient(circle_at_top,rgba(124,58,237,0.12),transparent_38%)] p-5 sm:p-8"><div className="grid w-full max-w-4xl gap-6 sm:grid-cols-2">{AREAS.map((item) => <button key={item.id} type="button" data-stardust-area-card={item.id} data-stardust-navigation={item.id} onClick={() => navigate(item.id)} className="group min-h-56 rounded-3xl border border-violet-300/20 bg-gradient-to-br from-violet-950/55 to-black/30 p-7 text-left transition hover:-translate-y-0.5 hover:border-violet-300/35"><div className="text-3xl text-violet-200">{item.icon}</div><h4 className="mt-5 font-serif text-xl font-bold text-violet-100">{item.name}</h4><p className="mt-3 text-sm leading-7 text-zinc-400">{item.description}</p><p className="mt-5 text-xs text-violet-300">进入{item.name} →</p></button>)}</div></main>}
      {(view === "workshop" || view === "turbulence") && <main className="min-h-0 flex-1 overflow-y-auto p-5 sm:p-8"><div data-stardust-area-grid={view} className="mx-auto grid w-full max-w-5xl gap-5 sm:grid-cols-2 lg:grid-cols-3">{TOOLS.filter((tool) => tool.area === view).map((tool) => <button key={tool.id} type="button" data-stardust-tool-card={tool.id} data-stardust-navigation={tool.id} onClick={() => navigate(tool.id)} className="group min-h-44 rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/35 to-black/30 p-6 text-left transition hover:-translate-y-0.5 hover:border-violet-300/35"><div className="text-2xl text-violet-200">{tool.icon}</div><h4 className="mt-4 text-base font-semibold text-violet-100">{tool.name}</h4><p className="mt-3 text-xs leading-6 text-zinc-400">{tool.description}</p></button>)}</div></main>}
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
              <p className="mt-3 text-sm leading-7 text-zinc-400">调查遗迹、收集物品，作出决定并迎接你的结局。</p>
              <button type="button" onClick={() => void startActivity("stardust.trpg.thorn_ruins")} className="mt-6 rounded-xl bg-amber-600 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-500">
                创建远征
              </button>
            </section>

            <section className="rounded-3xl border border-rose-300/20 bg-gradient-to-br from-rose-950/50 to-black/30 p-6">
              <div className="text-4xl">🐺</div>
              <h4 className="mt-4 text-xl font-bold text-rose-100">标准 7 人狼人杀</h4>
              <p className="mt-3 text-sm leading-7 text-zinc-400">选择身份，参与夜间行动与白天投票，找到隐藏在人群中的狼人。</p>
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
      {settingsVisited && <div hidden={view !== "settings"} className="min-h-0 flex-1 overflow-hidden"><StardustGlobalSettings onBusyChange={handleSettingsBusyChange} /></div>}
      {resourcesVisited && <div hidden={view !== "files" && view !== "notes" && view !== "knowledge"} className="min-h-0 flex-1 overflow-hidden"><StardustResourceWorkspace mode={resourceView} onBusyChange={handleResourcesBusyChange} /></div>}
      {drawingVisited && <div hidden={view !== "drawing"} className="min-h-0 flex-1 overflow-hidden"><StardustDrawingWorkspace onBusyChange={handleDrawingBusyChange} /></div>}
      {agentVisited && <div hidden={view !== "agent"} className="min-h-0 flex-1 overflow-hidden"><StardustAgentWorkspace onBusyChange={handleAgentBusyChange} /></div>}
      {codeVisited && <div hidden={view !== "code"} className="min-h-0 flex-1 overflow-hidden"><StardustCodeWorkspace onBusyChange={handleCodeBusyChange} /></div>}
      {chatVisited && <div hidden={view !== "chat"} className="min-h-0 flex-1 overflow-hidden"><StardustChatWorkspace purpose="chat" onBusyChange={handleChatBusyChange} /></div>}
      {translationVisited && <div hidden={view !== "translation"} className="min-h-0 flex-1 overflow-hidden"><StardustChatWorkspace purpose="translation" onBusyChange={handleTranslationBusyChange} /></div>}
    </div>
  </div>;
}
