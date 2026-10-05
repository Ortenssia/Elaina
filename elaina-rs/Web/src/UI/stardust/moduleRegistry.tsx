// Stardust modules. The shell renders its areas, tool menu, area cards and
// views only from this registry; every view is a lazily imported chunk.
import { lazy, type ComponentType, type LazyExoticComponent } from "react";
import { DEFAULT_STARDUST_SESSION_ID } from "../../Service/conversationSession";
import type { StardustResourceWorkspaceMode } from "../StardustResourceWorkspace";

export type StardustAreaId = "workshop" | "turbulence";

export interface StardustArea {
  id: StardustAreaId;
  name: string;
  icon: string;
  description: string;
}

/** Props the shell passes to every module view. */
export interface StardustModuleViewProps {
  /** The module the view shows; a view shared by several modules switches on it. */
  moduleId: string;
  /** Reports pending work. Any busy view blocks closing Stardust. */
  onBusyChange: (busy: boolean) => void;
}

/** A lazily imported view. Modules with the same view share one mounted instance. */
export interface StardustModuleView {
  key: string;
  Component: LazyExoticComponent<ComponentType<StardustModuleViewProps>>;
}

export interface StardustModule {
  id: string;
  area: StardustAreaId;
  name: string;
  icon: string;
  description: string;
  view: StardustModuleView;
  /** Mount on first visit and stay mounted while hidden, so drafts and pending writes survive navigation. */
  keepAlive: boolean;
  /** While the view is busy, every navigation is blocked, not only closing. */
  lockNavigationWhileBusy: boolean;
}

type ViewModule = Promise<{ default: ComponentType<StardustModuleViewProps> }>;
const view = (key: string, load: () => ViewModule): StardustModuleView => ({ key, Component: lazy(load) });

const resourceMode = (moduleId: string): StardustResourceWorkspaceMode =>
  moduleId === "notes" || moduleId === "knowledge" ? moduleId : "files";

const chatView = view("chat", () => import("../StardustChatWorkspace").then(({ default: Chat }) => ({
  default: ({ onBusyChange }: StardustModuleViewProps) => <Chat purpose="chat" onBusyChange={onBusyChange} />,
})));
const translationView = view("translation", () => import("../StardustChatWorkspace").then(({ default: Chat }) => ({
  default: ({ onBusyChange }: StardustModuleViewProps) => <Chat purpose="translation" onBusyChange={onBusyChange} />,
})));
const drawingView = view("drawing", () => import("../StardustDrawingWorkspace").then(({ default: Drawing }) => ({
  default: ({ onBusyChange }: StardustModuleViewProps) => <Drawing onBusyChange={onBusyChange} />,
})));
const agentView = view("agent", () => import("../StardustAgentWorkspace").then(({ default: Agent }) => ({
  default: ({ onBusyChange }: StardustModuleViewProps) => <Agent onBusyChange={onBusyChange} />,
})));
const codeView = view("code", () => import("../StardustCodeWorkspace").then(({ default: Code }) => ({
  default: ({ onBusyChange }: StardustModuleViewProps) => <Code onBusyChange={onBusyChange} />,
})));
const resourcesView = view("resources", () => import("../StardustResourceWorkspace").then(({ default: Resources }) => ({
  default: ({ moduleId, onBusyChange }: StardustModuleViewProps) => <Resources mode={resourceMode(moduleId)} onBusyChange={onBusyChange} />,
})));
const settingsView = view("settings", () => import("../StardustGlobalSettings").then(({ default: Settings }) => ({
  default: ({ onBusyChange }: StardustModuleViewProps) => <Settings onBusyChange={onBusyChange} />,
})));
const conversationView = view("conversation", () => import("../StardustConversation").then(({ default: Conversation }) => ({
  default: ({ onBusyChange }: StardustModuleViewProps) => <Conversation sessionId={DEFAULT_STARDUST_SESSION_ID} onBusyChange={onBusyChange} />,
})));
const activitiesView = view("activities", () => import("../StardustActivitiesWorkspace"));

export const STARDUST_AREAS: readonly StardustArea[] = [
  { id: "workshop", name: "魔女工坊", icon: "✦", description: "聊天、翻译、绘图与创作工具" },
  { id: "turbulence", name: "时空乱流", icon: "☽", description: "角色演绎与游戏，开启新的旅程" },
];

const kept = { keepAlive: true, lockNavigationWhileBusy: false };

export const STARDUST_MODULES: readonly StardustModule[] = [
  { id: "chat", area: "workshop", name: "普通聊天", icon: "◌", description: "与模型对话，比较回答，继续你的思考。", view: chatView, ...kept },
  { id: "translation", area: "workshop", name: "翻译", icon: "文", description: "选择语言，比较译文，找到合适的表达。", view: translationView, ...kept },
  { id: "drawing", area: "workshop", name: "绘图", icon: "▧", description: "描述想象中的画面，生成并收藏作品。", view: drawingView, ...kept },
  { id: "agent", area: "workshop", name: "Agent 助手", icon: "◇", description: "配置助手与工具，让它协助完成任务。", view: agentView, ...kept },
  { id: "code", area: "workshop", name: "Agent Code", icon: "⌘", description: "选择编码插件与项目，开始一段编码工作。", view: codeView, ...kept },
  { id: "files", area: "workshop", name: "文件", icon: "▤", description: "导入文档与图片，整理对话所需的资料。", view: resourcesView, ...kept },
  { id: "knowledge", area: "workshop", name: "知识库", icon: "⌕", description: "归集资料，查找相关内容和来源。", view: resourcesView, ...kept },
  { id: "notes", area: "workshop", name: "笔记", icon: "✎", description: "记录想法，编辑并保存你的笔记。", view: resourcesView, ...kept },
  { id: "settings", area: "workshop", name: "全局设置", icon: "⚙", description: "管理模型连接与 Stardust 的默认偏好。", view: settingsView, ...kept },
  // A running chapter owns its event listener, so leaving it mid-turn is blocked.
  { id: "conversation", area: "turbulence", name: "演绎篇章", icon: "☽", description: "与角色进入场景，续写属于你的故事。", view: conversationView, keepAlive: false, lockNavigationWhileBusy: true },
  { id: "activities", area: "turbulence", name: "游戏", icon: "✧", description: "探索荆棘遗迹，或加入狼人杀对局。", view: activitiesView, keepAlive: false, lockNavigationWhileBusy: false },
];

/** Distinct views in registry order; a shared view appears once. */
export const STARDUST_VIEWS: readonly StardustModuleView[] = STARDUST_MODULES
  .map((module) => module.view)
  .filter((item, index, all) => all.indexOf(item) === index);

export const findStardustModule = (id: string): StardustModule | undefined =>
  STARDUST_MODULES.find((module) => module.id === id);

export const findStardustArea = (id: string): StardustArea | undefined =>
  STARDUST_AREAS.find((area) => area.id === id);
