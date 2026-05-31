import React from "react";
import type { DialogueMessage } from "../DialoguePlatform";
import type { CharacterCard } from "../../dialogues/agents";

export interface CartridgeProps {
  roomMessages: DialogueMessage[];
  setRoomMessages: React.Dispatch<React.SetStateAction<DialogueMessage[]>>;
  activeAgents: string[];
  setActiveAgents: React.Dispatch<React.SetStateAction<string[]>>;
  typingAgent: string | null;
  setTypingAgent: React.Dispatch<React.SetStateAction<string | null>>;
  characterPool: Record<string, CharacterCard>;
  setCharacterPool: React.Dispatch<React.SetStateAction<Record<string, CharacterCard>>>;
  playSystemTts: (text: string, mood?: string) => Promise<void>;
  scrollToBottom: () => void;
  fetchAgentResponse: (agentId: string, customSystemPrompt: string, history: DialogueMessage[]) => Promise<string>;
  parseAndVoiceElaina: (rawText: string) => void;
  getNamesMap: () => Record<string, string>;
  inputValue: string;
  setInputValue: React.Dispatch<React.SetStateAction<string>>;
  
  // Generic Game State slot managed by the active cartridge
  gameState: any;
  setGameState: React.Dispatch<React.SetStateAction<any>>;

  // Custom overlay triggers (flash transitions, dice spins, etc.)
  setDiceRolling: (rolling: boolean) => void;
  setTransitionFlash: (flash: "day" | "night" | null) => void;
}

export interface GameCartridge {
  id: string;
  name: string;
  icon: string;
  
  // Initialize the game with options from setup lobby
  onInsert?: (
    props: CartridgeProps,
    options?: {
      chosenAgentIds: string[];
      werewolfPlayerCount?: number;
      werewolfPlayerRoleChoice?: string;
    }
  ) => void;
  
  // Restore game from a saved session state
  onRestore?: (props: CartridgeProps, savedState: any) => void;

  // Get current game state to serialize to localStorage
  getSaveState?: () => any;

  // Custom message interception: returns true if cartridge fully handled the turn
  onUserMessage?: (text: string, props: CartridgeProps) => Promise<boolean>;

  // Sidebar component to render on the right side
  SidebarPanel: React.FC<CartridgeProps>;

  // Dynamically configure input box UI
  getInputConfig?: (props: CartridgeProps) => {
    placeholder?: string;
    disabled?: boolean;
  };
}
