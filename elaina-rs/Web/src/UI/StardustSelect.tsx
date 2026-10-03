import React, { useState, useRef, useEffect, useCallback } from "react";

export interface StardustSelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

export interface StardustSelectProps extends Omit<React.SelectHTMLAttributes<HTMLSelectElement>, "onChange"> {
  options: StardustSelectOption[];
  onChange: (value: string) => void;
  buttonClassName?: string;
  menuClassName?: string;
  placeholder?: string;
}

export default function StardustSelect({
  "aria-label": ariaLabel,
  name,
  value,
  options,
  disabled = false,
  onChange,
  className = "",
  buttonClassName = "",
  menuClassName = "",
  placeholder = "请选择…",
  ...rest
}: StardustSelectProps) {
  const [isOpen, setIsOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const selectRef = useRef<HTMLSelectElement>(null);

  const selectedOption = options.find((opt) => opt.value === value);
  const displayLabel = selectedOption?.label ?? (options.length === 0 ? placeholder : value || placeholder);

  // Close on outside pointer click
  useEffect(() => {
    if (!isOpen) return;
    const handlePointerDown = (event: PointerEvent) => {
      if (containerRef.current && !containerRef.current.contains(event.target as Node)) {
        setIsOpen(false);
      }
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setIsOpen(false);
      }
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [isOpen]);

  const handleSelect = useCallback(
    (nextVal: string) => {
      if (disabled) return;
      onChange(nextVal);
      setIsOpen(false);
    },
    [disabled, onChange]
  );

  return (
    <div ref={containerRef} className={`relative inline-block ${className}`}>
      {/* 
        Native select element kept in DOM for automated test suites, headless inspection,
        and screen readers. Hidden from pointer events to prevent OS-native grey menus.
      */}
      <select
        ref={selectRef}
        aria-label={ariaLabel}
        name={name}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
        tabIndex={-1}
        className="sr-only absolute h-0 w-0 pointer-events-none opacity-0"
        aria-hidden="true"
        {...rest}
      >
        {options.map((opt) => (
          <option key={opt.value} value={opt.value} disabled={opt.disabled}>
            {opt.label}
          </option>
        ))}
      </select>

      {/* Custom Glassmorphic Trigger Button */}
      <button
        type="button"
        disabled={disabled}
        onClick={() => setIsOpen((prev) => !prev)}
        className={
          buttonClassName ||
          "flex w-full items-center justify-between gap-2 rounded-xl border border-violet-300/20 bg-[#160b2b]/90 px-3 py-1.5 text-xs font-medium text-violet-200 shadow-inner backdrop-blur-md transition-all hover:border-violet-300/40 hover:bg-[#1a0e33] focus:border-violet-400 focus:outline-none disabled:cursor-not-allowed disabled:opacity-35"
        }
      >
        <span className="truncate">{displayLabel}</span>
        <span
          className={`shrink-0 text-[10px] text-violet-300/70 transition-transform duration-200 ${
            isOpen ? "rotate-180" : ""
          }`}
        >
          ▾
        </span>
      </button>

      {/* Floating Glassmorphic Menu */}
      {isOpen && (
        <div
          role="listbox"
          className={
            menuClassName ||
            "absolute left-0 top-full z-50 mt-1.5 min-w-full w-max max-h-60 overflow-y-auto space-y-1 rounded-2xl border border-violet-300/25 bg-[#140b24]/95 p-1.5 shadow-[0_16px_36px_rgba(0,0,0,0.85),0_0_20px_rgba(124,58,237,0.25)] backdrop-blur-2xl"
          }
        >
          {options.length === 0 ? (
            <div className="px-3 py-2 text-xs text-zinc-500 italic">{placeholder}</div>
          ) : (
            options.map((opt) => {
              const isSelected = opt.value === value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  disabled={opt.disabled || disabled}
                  onClick={() => handleSelect(opt.value)}
                  className={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-2 text-left text-xs transition-all ${
                    isSelected
                      ? "bg-violet-600/30 font-semibold text-white border border-violet-400/30 shadow-[0_0_8px_rgba(168,85,247,0.2)]"
                      : "text-zinc-300 hover:bg-white/10 hover:text-white"
                  } disabled:opacity-40 disabled:cursor-not-allowed`}
                >
                  <span className="truncate">{opt.label}</span>
                  {isSelected && <span className="text-[10px] text-amber-300">✦</span>}
                </button>
              );
            })
          )}
        </div>
      )}
    </div>
  );
}
