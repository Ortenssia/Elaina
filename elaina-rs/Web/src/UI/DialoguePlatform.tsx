import { useEffect, useRef, useState } from "react";
import { AGENT_PRESETS, type CharacterCard } from "../dialogues/agents";
import { type GameMode } from "../dialogues/games";
import { startGameMode } from "../dialogues/gameModeRegistry";
import GameSetupLobby from "../components/GameSetupLobby";
import WorldBookSummonModal from "../components/WorldBookSummonModal";
import { commandBus } from "../Service/commandBus";
import { playClickSound, playNightfallSound } from "../Service/soundEffects";
import { getCartridge } from "./GameCartridge/GameSlot";
import { DialogueHistory } from "./DialoguePlatform/DialogueHistory";
import { DialogueInput } from "./DialoguePlatform/DialogueInput";
import type { CartridgeProps } from "./GameCartridge/GameCartridge";
import StardustActivityPanel from "./StardustActivityPanel";
import ThornRuinsActivityRenderer from "./ThornRuinsActivityRenderer";
import WerewolfActivityRenderer from "./WerewolfActivityRenderer";
import activityProtocol from "../Service/activityProtocol";

const FREE_CHAT_CONVERSATION_ID = "stardust.free_chat.main";

export interface DialogueMessage {
  id: string;
  sender: string; // "user" | "elaina" | "gm" | "saya" | "amnesia" | "sheila" | "system"
  name: string;
  emoji: string;
  color: string;
  text: string;
  jaText?: string;
  timestamp: string;
}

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

export default function DialoguePlatform({ actions, model }: Props) {
  const { show } = model;
  const { onClose } = actions;
  // Navigation: "history" | "lobby" | "game"
  const [view, setView] = useState<"history" | "lobby" | "game" | "stardust">("lobby");
  const [stardustInstanceId, setStardustInstanceId] = useState<string | null>(null);
  const [stardustCartridgeId, setStardustCartridgeId] = useState<string | null>(null);
  const [gameMode, setGameMode] = useState<GameMode>("free_chat");

  // History states
  const [historyMessages, setHistoryMessages] = useState<any[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);

  // Platform states
  const [roomMessages, setRoomMessages] = useState<DialogueMessage[]>([]);
  const [activeAgents, setActiveAgents] = useState<string[]>(["elaina"]);
  const [inputValue, setInputValue] = useState("");
  const [typingAgent, setTypingAgent] = useState<string | null>(null);

  // Generic Game State slot managed by the active cartridge
  const [gameState, setGameState] = useState<any>(null);

  // Overlay states
  const [transitionFlash, setTransitionFlash] = useState<"day" | "night" | null>(null);
  const [diceRolling, setDiceRolling] = useState(false);

  // Character pool & World book states
  const [characterPool, setCharacterPool] = useState<Record<string, CharacterCard>>(AGENT_PRESETS);
  const [showWorldBookModal, setShowWorldBookModal] = useState(false);
  const [werewolfRoleChoice, setWerewolfRoleChoice] = useState<string>("random");

  const scrollRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  const playSystemTts = async (text: string, mood = "Normal") => {
    try {
      await commandBus.synthesizeSpeech(text, mood);
    } catch (e) {
      console.warn("System TTS failed:", e);
    }
  };

  const scrollToBottom = () => {
    setTimeout(() => {
      if (scrollRef.current) {
        scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
      }
    }, 50);
  };

  useEffect(() => {
    if (show) {
      if (view === "history") {
        loadHistory();
      }
      scrollToBottom();
    }
  }, [show, view]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (showWorldBookModal) {
          setShowWorldBookModal(false);
        } else if (view !== "lobby") {
          setView("lobby");
        } else {
          onClose();
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [showWorldBookModal, view, onClose]);

  // Auto-save game state to localStorage
  useEffect(() => {
    if (view === "game" && (gameMode === "trpg" || gameMode === "werewolf")) {
      if (gameMode === "werewolf" && gameState?.phase === "game_over") {
        localStorage.removeItem("elaina_saved_game_session");
        return;
      }
      const session = {
        gameMode,
        roomMessages,
        activeAgents,
        trpgState: gameMode === "trpg" ? gameState : undefined,
        werewolfState: gameMode === "werewolf" ? gameState : undefined,
      };
      localStorage.setItem("elaina_saved_game_session", JSON.stringify(session));
    }
  }, [view, gameMode, roomMessages, activeAgents, gameState]);

  const loadHistory = async () => {
    setHistoryLoading(true);
    try {
      const history = await commandBus.getDialogueHistory(100);
      setHistoryMessages(history.reverse());
    } catch (e) {
      console.error("Failed to load dialogue history:", e);
    } finally {
      setHistoryLoading(false);
    }
  };

  const getNamesMap = (): Record<string, string> => {
    const map: Record<string, string> = { user: "旅行者" };
    Object.values(characterPool).forEach((char) => {
      map[char.id] = char.name;
    });
    return map;
  };

  const handleResumeGame = () => {
    const saved = localStorage.getItem("elaina_saved_game_session");
    if (!saved) return;
    try {
      const session = JSON.parse(saved);
      setGameMode(session.gameMode);
      setRoomMessages(session.roomMessages);
      setActiveAgents(session.activeAgents);
      
      const cartridge = getCartridge(session.gameMode);
      const props = createCartridgeProps("");
      if (cartridge.onRestore) {
        cartridge.onRestore(props, session.gameMode === "trpg" ? session.trpgState : session.werewolfState);
      }
      
      setView("game");
      scrollToBottom();
      playClickSound();
    } catch (e) {
      console.error("Failed to resume saved game:", e);
    }
  };

  const handleStartGame = (
    mode: GameMode,
    chosenAgentIds: string[],
    werewolfPlayerCount?: number,
    werewolfPlayerRoleChoice?: string
  ) => {
    setGameMode(mode);
    setView("game");
    setInputValue("");
    setTypingAgent(null);

    const startResult = startGameMode(mode, {
      characterPool,
      chosenAgentIds,
      werewolfPlayerCount,
      werewolfPlayerRoleChoice,
      currentWerewolfRoleChoice: werewolfRoleChoice,
    });

    setActiveAgents(startResult.activeAgents);
    if (mode === "trpg") {
      setGameState(startResult.trpgState);
    } else if (mode === "werewolf") {
      setGameState(startResult.werewolfState);
      setWerewolfRoleChoice(startResult.werewolfRoleChoice || "random");
    } else {
      setGameState(null);
    }

    if (startResult.sound === "click") {
      playClickSound();
    } else if (startResult.sound === "nightfall") {
      playNightfallSound();
    }

    setRoomMessages([
      {
        id: `msg_${Date.now()}_init`,
        ...startResult.message,
        timestamp: new Date().toISOString(),
      },
    ]);
    
    if (startResult.transitionFlash) {
      setTransitionFlash(startResult.transitionFlash);
      setTimeout(() => setTransitionFlash(null), startResult.transitionDurationMs || 1000);
    }
    
    void playSystemTts(startResult.systemTts.text, startResult.systemTts.mood);
    scrollToBottom();
  };

  const handleStartStardust = async (cartridgeId = "stardust.counter") => {
    const instanceId = `stardust_${Date.now()}`;
    try {
      const created = await activityProtocol.createActivity(instanceId, cartridgeId);
      setStardustInstanceId(created.id);
      setStardustCartridgeId(created.cartridge_id);
      setView("stardust");
      playClickSound();
    } catch (error) {
      console.error("Failed to create Stardust Activity:", error);
    }
  };

  const handleStartAuthoritativeWerewolf = async (role: string) => {
    await handleStartStardust(`stardust.werewolf.standard7.${role}`);
  };

  const handleStartAuthoritativeTrpg = async () => {
    await handleStartStardust("stardust.trpg.thorn_ruins");
  };

  const handleImportLegacyWerewolf = async () => {
    const saved = localStorage.getItem("elaina_saved_game_session");
    if (!saved) return;
    try {
      const imported = await activityProtocol.importLegacyWerewolf(JSON.parse(saved));
      setStardustInstanceId(imported.id);
      setStardustCartridgeId(imported.cartridge_id);
      setView("stardust");
      playClickSound();
    } catch (error) {
      console.error("Failed to migrate legacy Werewolf game:", error);
      alert("该存档不是受支持的旧版狼人杀状态，原存档未被修改。");
    }
  };

  const fetchAgentResponse = async (agentId: string, customSystemPrompt: string, history: DialogueMessage[]): Promise<string> => {
    setTypingAgent(agentId);
    
    const normalized: { role: "user" | "assistant"; content: string }[] = [];
    for (const msg of history) {
      const role = msg.sender === agentId ? "assistant" : "user";
      const content = `[${msg.name}]: ${msg.text}`;
      
      if (normalized.length > 0 && normalized[normalized.length - 1].role === role) {
        normalized[normalized.length - 1].content += `\n\n${content}`;
      } else {
        normalized.push({ role, content });
      }
    }
    
    if (normalized.length > 0 && normalized[0].role === "assistant") {
      normalized.unshift({
        role: "user",
        content: "请开始游戏/继续对话。",
      });
    }

    try {
      const reply = await commandBus.sendCustomAgentMessage({
        provider: "",
        model: "",
        system_prompt: customSystemPrompt,
        messages: normalized,
        ...(gameMode === "free_chat"
          ? {
              conversation_id: FREE_CHAT_CONVERSATION_ID,
              participant_id: agentId,
            }
          : {}),
      });
      return reply;
    } catch (e) {
      console.error(`LLM call failed for agent ${agentId}:`, e);
      return "[由于魔法能量不稳定，角色暂时陷入了沉思...]";
    } finally {
      setTypingAgent(null);
    }
  };

  const triggerElainaVoice = async (text: string, mood: string) => {
    try {
      await commandBus.synthesizeSpeech(text, mood);
    } catch (e) {
      console.warn("TTS synthesis ignored or failed in custom mode:", e);
    }
  };

  const parseAndVoiceElaina = (rawText: string) => {
    const jaMatch = rawText.match(/【JA】\s*\n?([\s\S]*?)(【ZH】|\[ZH\]|$)/);
    const moodMatch = rawText.match(/【MOOD】\s*\n?([a-zA-Z\s]+)/);
    
    let ja = "";
    if (jaMatch) {
      ja = jaMatch[1].trim();
    } else {
      ja = rawText.replace(/【[^】]+】/g, "").trim();
    }
    
    let mood = "Normal";
    if (moodMatch) {
      mood = moodMatch[1].trim();
    }

    if (ja) {
      void triggerElainaVoice(ja, mood);
    }
  };

  const createCartridgeProps = (sentText: string): CartridgeProps => ({
    roomMessages,
    setRoomMessages,
    activeAgents,
    setActiveAgents,
    typingAgent,
    setTypingAgent,
    characterPool,
    setCharacterPool,
    playSystemTts,
    scrollToBottom,
    fetchAgentResponse,
    parseAndVoiceElaina,
    getNamesMap,
    inputValue: sentText,
    setInputValue,
    gameState,
    setGameState,
    setDiceRolling,
    setTransitionFlash,
  });

  const handleSendMessage = async () => {
    if (!inputValue.trim() || typingAgent) return;

    const userText = inputValue.trim();
    setInputValue("");

    const cartridge = getCartridge(gameMode);
    const props = createCartridgeProps(userText);

    if (cartridge.onUserMessage) {
      const handled = await cartridge.onUserMessage(userText, props);
      if (handled) return;
    }

    const userMsg: DialogueMessage = {
      id: `msg_${Date.now()}_user`,
      sender: "user",
      name: "旅行者",
      emoji: "🎒",
      color: "rgba(255, 255, 255, 0.15)",
      text: userText,
      timestamp: new Date().toISOString(),
    };
    setRoomMessages((prev) => [...prev, userMsg]);
    scrollToBottom();
  };

  if (!show) return null;

  const activeCartridge = getCartridge(gameMode);
  const inputConfig = activeCartridge.getInputConfig
    ? activeCartridge.getInputConfig(createCartridgeProps(inputValue))
    : { placeholder: "输入你的言论...", disabled: !!typingAgent };

  const SidebarPanel = activeCartridge.SidebarPanel;
  const stardustRenderer = stardustCartridgeId?.startsWith("stardust.werewolf")
    ? WerewolfActivityRenderer
    : stardustCartridgeId === "stardust.trpg.thorn_ruins"
      ? ThornRuinsActivityRenderer
      : undefined;

  return (
    <div
      className={`w-full h-full border border-[var(--elaina-border-glass)] rounded-[32px] shadow-[0_16px_64px_rgba(0,0,0,0.7),inset_0_0_20px_rgba(196,168,245,0.05)] flex flex-col z-30 pointer-events-auto text-[var(--elaina-text-main)] font-sans overflow-hidden transition-all duration-500 ${
        view === "stardust"
          ? "bg-[#08050f]"
          : "bg-[var(--elaina-bg-glass)] backdrop-blur-3xl"
      }`}
    >
      {/* HEADER NAVBAR */}
      <div 
        className={`flex justify-between items-center border-b border-[var(--elaina-border-glass)] cursor-move select-none shadow-[0_4px_32px_rgba(0,0,0,0.4)] relative overflow-hidden ${
          view === "stardust"
            ? "px-6 py-3 bg-[#120a20]"
            : "px-6 py-5 bg-[var(--elaina-bg-deep)]/60 backdrop-blur-xl"
        }`}
        data-tauri-drag-region
      >
        <div className="absolute inset-0 bg-gradient-to-r from-transparent via-[var(--elaina-purple-glow)]/10 to-transparent opacity-50 pointer-events-none" />
        <div className="flex items-center gap-3 relative z-10" data-tauri-drag-region>
          <span className="text-2xl animate-starShimmer" data-tauri-drag-region>✨</span>
          <div data-tauri-drag-region>
            <h3 className="text-lg font-bold bg-gradient-to-r from-[var(--elaina-gold)] to-[var(--elaina-primary-light)] bg-clip-text text-transparent drop-shadow-md" data-tauri-drag-region>
              {view === "lobby" ? "星辰之屑 (小游戏大厅)" : view === "history" ? "星屑之忆 (往昔记忆)" : view === "stardust" ? "星辰之屑 · 权威对局" : `星辰之屑对话大厅 - ${activeCartridge.name}`}
            </h3>
            <p className="text-xs text-[var(--elaina-text-muted)] mt-0.5" data-tauri-drag-region>
              {view === "lobby" ? "与魔女们一起跑团、玩狼人杀、开启群聊派对" : view === "history" ? "翻阅以前和你产生的直接回忆" : view === "stardust" ? "规则、身份与行动均由 Rust 权威运行时裁决" : "这是一个类似于 Silly Tavern 的沉浸式多代理对话 environments"}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-3 relative z-10" data-no-drag>
          {view === "lobby" && (
            <button
              onClick={() => void handleStartStardust()}
              className="px-3 py-1.5 text-xs bg-cyan-950/40 border border-cyan-400/40 text-cyan-200 rounded-xl hover:bg-cyan-900/60 transition-all font-medium"
            >
              Stardust V6
            </button>
          )}
          {view !== "lobby" && (
            <button
              onClick={() => setView("lobby")}
              className="px-3 py-1.5 text-xs bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] rounded-xl hover:bg-[var(--elaina-bg-surface)] hover:text-white transition-all text-[var(--elaina-text-muted)] font-medium shadow-sm hover:shadow-[0_0_8px_var(--elaina-purple-glow)]"
            >
              ↩️ 返回大厅
            </button>
          )}
          {view !== "stardust" && (
            <button
              onClick={() => setShowWorldBookModal(true)}
              className="px-3 py-1.5 text-xs bg-amber-950/40 border border-[var(--elaina-gold)]/40 text-[var(--elaina-gold)] rounded-xl hover:bg-amber-950/60 hover:shadow-[0_0_12px_var(--elaina-gold-glow)] transition-all font-medium flex items-center gap-1"
            >
              📖 世界书召唤
            </button>
          )}
          {view !== "history" && view !== "stardust" && (
            <button
              onClick={() => setView("history")}
              className="px-3 py-1.5 text-xs bg-[var(--elaina-primary)]/20 border border-[var(--elaina-primary)]/40 text-[var(--elaina-primary-light)] rounded-xl hover:bg-[var(--elaina-primary)]/40 hover:shadow-[0_0_12px_var(--elaina-purple-glow)] transition-all font-medium"
            >
              📖 往昔记录
            </button>
          )}
          <button
            onClick={onClose}
            className="text-[var(--elaina-text-muted)] hover:text-[var(--elaina-rose-glow)] transition-colors text-2xl px-2 leading-none hover:scale-110"
          >
            ×
          </button>
        </div>
      </div>

      {/* LOBBY VIEW */}
      {view === "lobby" && (
        <GameSetupLobby
          characterPool={characterPool}
          onStartGame={handleStartGame}
          onResumeGame={handleResumeGame}
          onImportLegacyWerewolf={handleImportLegacyWerewolf}
          onStartAuthoritativeTrpg={handleStartAuthoritativeTrpg}
          onStartAuthoritativeWerewolf={handleStartAuthoritativeWerewolf}
          hasSavedGame={!!localStorage.getItem("elaina_saved_game_session")}
        />
      )}

      {/* ORIGINAL DIALOGUE HISTORY VIEW */}
      {view === "history" && (
        <div className="flex-1 overflow-y-auto p-6 space-y-6">
          {historyLoading ? (
            <div className="text-center py-20 text-zinc-400 animate-pulse tracking-widest">
              正在唤醒记忆...
            </div>
          ) : historyMessages.length === 0 ? (
            <div className="text-center py-20 text-zinc-400 italic">
              这里空空如也，或许旅行才刚刚开始呢。
            </div>
          ) : (
            <div className="space-y-4 max-w-[90%] mx-auto">
              {historyMessages.map((msg, i) => {
                const isElaina = msg.sender === "elaina";
                return (
                  <div key={msg.id || i} className={`flex flex-col ${isElaina ? "items-start" : "items-end ml-auto"}`}>
                    <div className="text-[11px] mb-1 text-zinc-500">
                      {isElaina ? "灰之魔女 伊蕾娜" : "旅行者"}
                      <span className="ml-2">{new Date(msg.timestamp).toLocaleString()}</span>
                    </div>
                    <div className={`p-4 rounded-xl border max-w-full ${isElaina ? "bg-purple-950/20 border-purple-500/20 text-left" : "bg-white/5 border-white/10 text-right"}`}>
                      <div className="text-sm text-zinc-100 whitespace-pre-wrap">{msg.zh_text}</div>
                      {msg.ja_text && isElaina && (
                        <div className="text-xs text-zinc-400 mt-2 border-t border-purple-500/10 pt-2 font-mono">
                          {msg.ja_text}
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {view === "stardust" && stardustInstanceId && (
        <div className="flex-1 min-h-0 overflow-hidden bg-[radial-gradient(circle_at_top_left,rgba(124,58,237,0.12),transparent_32%),linear-gradient(145deg,#08050f_0%,#10091a_55%,#07040c_100%)] p-4">
          <StardustActivityPanel
            instanceId={stardustInstanceId}
            participantId="user"
            renderer={stardustRenderer}
          />
        </div>
      )}

      {/* DIALOGUE PLATFORM */}
      {view === "game" && (
        <div className="flex-1 flex overflow-hidden">
          {/* Main Chat Area */}
          <div className="flex-1 flex flex-col overflow-hidden border-r border-white/10 relative">
            {/* Visual Transitions Flash */}
            {transitionFlash && (
              <div
                className={`absolute inset-0 z-50 pointer-events-none flex items-center justify-center ${
                  transitionFlash === "day" ? "animate-dayFlash" : "animate-nightFade"
                }`}
              >
                {transitionFlash === "night" && (
                  <div className="text-zinc-100 text-sm font-bold bg-black/60 px-4 py-2 rounded-full border border-indigo-500/30 flex items-center gap-2 tracking-widest backdrop-blur-sm animate-pulse">
                    🌙 天黑请闭眼
                  </div>
                )}
                {transitionFlash === "day" && (
                  <div className="text-amber-100 text-sm font-bold bg-amber-950/60 px-4 py-2 rounded-full border border-amber-500/30 flex items-center gap-2 tracking-widest backdrop-blur-sm animate-pulse">
                    ☀️ 天亮了
                  </div>
                )}
              </div>
            )}
            
            {/* 3D Dice Spinner Overlay */}
            {diceRolling && (
              <div className="absolute inset-0 bg-[var(--elaina-bg-deep)]/70 backdrop-blur-md z-40 flex flex-col items-center justify-center gap-4 animate-scaleUp">
                <svg
                  width="110"
                  height="110"
                  viewBox="0 0 24 24"
                  fill="none"
                  className="animate-diceD20Spin text-purple-400 drop-shadow-[0_0_15px_rgba(168,85,247,0.6)]"
                >
                  <polygon points="12,2 22,8 22,16 12,22 2,16 2,8" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
                  <polygon points="12,2 12,22" stroke="currentColor" strokeWidth="0.8" strokeDasharray="1 1" />
                  <polygon points="2,8 22,8" stroke="currentColor" strokeWidth="0.8" strokeDasharray="1 1" />
                  <polygon points="2,16 22,16" stroke="currentColor" strokeWidth="0.8" strokeDasharray="1 1" />
                  <polygon points="12,2 2,8" stroke="currentColor" strokeWidth="1" />
                  <polygon points="12,2 22,8" stroke="currentColor" strokeWidth="1" />
                  <polygon points="2,8 12,12" stroke="currentColor" strokeWidth="1" />
                  <polygon points="22,8 12,12" stroke="currentColor" strokeWidth="1" />
                  <polygon points="12,2 12,12" stroke="currentColor" strokeWidth="1" />
                  <polygon points="12,12 2,16" stroke="currentColor" strokeWidth="1" />
                  <polygon points="12,12 22,16" stroke="currentColor" strokeWidth="1" />
                  <polygon points="12,12 12,22" stroke="currentColor" strokeWidth="1" />
                  <polygon points="12,22 2,16" stroke="currentColor" strokeWidth="1" />
                  <polygon points="12,22 22,16" stroke="currentColor" strokeWidth="1" />
                </svg>
                <div className="text-zinc-200 text-sm font-bold tracking-widest animate-pulse border-b border-purple-500/20 pb-1 flex items-center gap-1.5 font-serif">
                  ✨ 命运之骰正在裁决... ✨
                </div>
              </div>
            )}

            <DialogueHistory
              roomMessages={roomMessages}
              typingAgent={typingAgent}
              characterPool={characterPool}
              scrollRef={scrollRef}
            />

            <DialogueInput
              inputRef={inputRef}
              inputValue={inputValue}
              setInputValue={setInputValue}
              handleSendMessage={handleSendMessage}
              placeholder={inputConfig.placeholder || ""}
              disabled={!!inputConfig.disabled}
            />
          </div>

          {/* Interactive Game Sidebar Controls */}
          <div className="w-[230px] bg-slate-900/40 p-4 flex flex-col gap-4 overflow-y-auto">
            <SidebarPanel {...createCartridgeProps(inputValue)} />
          </div>
        </div>
      )}

      {/* World Book Summon Modal */}
      <WorldBookSummonModal
        show={showWorldBookModal}
        onClose={() => setShowWorldBookModal(false)}
        characterPool={characterPool}
        onSummonSuccess={(card: CharacterCard) => {
          setCharacterPool((prev) => ({
            ...prev,
            [card.id]: card,
          }));
        }}
      />
    </div>
  );
}
