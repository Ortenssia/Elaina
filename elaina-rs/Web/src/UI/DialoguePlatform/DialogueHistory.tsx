import React from "react";
import type { DialogueMessage } from "../DialoguePlatform";
import type { CharacterCard } from "../../dialogues/agents";

interface DialogueHistoryProps {
  roomMessages: DialogueMessage[];
  typingAgent: string | null;
  characterPool: Record<string, CharacterCard>;
  scrollRef: React.RefObject<HTMLDivElement | null>;
}

export const DialogueHistory: React.FC<DialogueHistoryProps> = ({
  roomMessages,
  typingAgent,
  characterPool,
  scrollRef,
}) => {
  return (
    <div
      ref={scrollRef}
      className="flex-1 overflow-y-auto p-6 space-y-4 scrollbar-thin scrollbar-thumb-white/10"
    >
      {roomMessages.map((msg) => {
        const isUser = msg.sender === "user";
        const isGm = msg.sender === "gm";
        const isSystem = msg.sender === "system";

        return (
          <div
            key={msg.id}
            className={`flex gap-3 max-w-[85%] ${
              isUser ? "ml-auto flex-row-reverse" : ""
            } ${isSystem || isGm ? "max-w-full mx-auto" : ""}`}
          >
            {/* Avatar Icon */}
            {!isSystem && !isGm && (
              <div className="w-10 h-10 rounded-full bg-white/10 flex items-center justify-center text-xl shrink-0 border border-white/20">
                {msg.emoji}
              </div>
            )}

            {/* Speech Box */}
            <div className="flex flex-col">
              {!isSystem && !isGm && (
                <span className={`text-xs text-zinc-400 mb-1 ${isUser ? "text-right" : ""}`}>
                  {msg.name}
                </span>
              )}
              
              <div
                style={{
                  backgroundColor: msg.color,
                }}
                className={`p-4 rounded-2xl border ${
                  isUser
                    ? "border-white/15 rounded-tr-sm"
                    : isSystem
                    ? "border-red-500/20 rounded-xl"
                    : isGm
                    ? "border-amber-500/20 rounded-xl font-serif text-amber-100"
                    : "border-purple-500/15 rounded-tl-sm"
                }`}
              >
                <div className={`text-sm leading-relaxed whitespace-pre-wrap ${isGm ? "italic" : ""}`}>
                  {msg.text}
                </div>
              </div>
            </div>
          </div>
        );
      })}

      {/* Typing indicator */}
      {typingAgent && (
        <div className="flex gap-3 max-w-[85%]">
          <div className="w-10 h-10 rounded-full bg-white/10 flex items-center justify-center text-xl border border-white/20 animate-pulse">
            {characterPool[typingAgent]?.emoji ?? "⏳"}
          </div>
          <div className="flex flex-col">
            <span className="text-xs text-zinc-500 mb-1">{characterPool[typingAgent]?.name}</span>
            <div className="px-4 py-3 bg-white/5 border border-white/10 rounded-2xl rounded-tl-sm flex items-center gap-1.5">
              <span className="w-1.5 h-1.5 bg-zinc-400 rounded-full animate-bounce"></span>
              <span className="w-1.5 h-1.5 bg-zinc-400 rounded-full animate-bounce [animation-delay:0.2s]"></span>
              <span className="w-1.5 h-1.5 bg-zinc-400 rounded-full animate-bounce [animation-delay:0.4s]"></span>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
export default DialogueHistory;
