import React from "react";

interface DialogueInputProps {
  inputValue: string;
  setInputValue: (val: string) => void;
  handleSendMessage: () => void;
  placeholder: string;
  disabled: boolean;
  inputRef: React.RefObject<HTMLTextAreaElement | null>;
}

export const DialogueInput: React.FC<DialogueInputProps> = ({
  inputValue,
  setInputValue,
  handleSendMessage,
  placeholder,
  disabled,
  inputRef,
}) => {
  return (
    <div className="p-4 border-t border-white/10 bg-white/5 flex gap-2">
      <textarea
        ref={inputRef}
        value={inputValue}
        onChange={(e) => setInputValue(e.target.value)}
        placeholder={placeholder}
        className="flex-1 bg-black/40 border border-white/10 rounded-xl px-4 py-3 text-sm focus:outline-none focus:border-purple-500/50 text-zinc-100 placeholder-zinc-500 resize-none h-[48px]"
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            if (!disabled) {
              handleSendMessage();
            }
          }
        }}
      />
      <button
        onClick={handleSendMessage}
        disabled={disabled || !inputValue.trim()}
        className="px-5 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-500 hover:to-indigo-500 text-white rounded-xl text-sm font-semibold transition-all disabled:opacity-50 disabled:cursor-not-allowed shrink-0"
      >
        发送
      </button>
    </div>
  );
};
export default DialogueInput;
