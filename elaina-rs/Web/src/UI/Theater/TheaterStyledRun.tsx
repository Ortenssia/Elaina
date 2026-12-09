import React from "react";
import type { TheaterTextRun } from "./theaterRichText";
import type { TheaterTypographyConfig } from "./theaterTypography";

/**
 * Shared semantic ink renderer used by both `TheaterWindow` and `TheaterCodexView`
 * live preview, ensuring pixel-exact parity between customized typography settings
 * and the storybook page.
 */
export function renderTheaterStyledRun(
  run: TheaterTextRun,
  textSlice: string,
  keyPrefix: string,
  typography: TheaterTypographyConfig,
  freshStartInSlice?: number,
): React.ReactNode {
  if (run.isLineBreak) {
    return <br key={keyPrefix} />;
  }

  // Fenced monospace block (ASCII plates, logs, letters, or raw-preserved status frames)
  if (run.codeBlock) {
    return (
      <span
        key={keyPrefix}
        className="my-2.5 block overflow-x-auto rounded-[9px] border border-[#D4C09B]/85 bg-[#F5ECDB]/92 px-3 py-2.5 font-mono text-[12px] leading-[1.6] text-[#3B2E24] whitespace-pre shadow-[inset_0_1px_0_rgba(255,253,246,0.75)] select-text"
      >
        {textSlice}
      </span>
    );
  }

  const roleKey = run.semantic ?? "narration";
  const roleStyle = typography.roles[roleKey] ?? typography.roles.narration;

  // Build inline style & classes. Explicit card author `<font color>` / `<span>` takes precedence.
  const style: React.CSSProperties = {};
  const classes: string[] = [];

  if (run.code) {
    classes.push(
      "px-1 py-0.5 rounded bg-[#EFE6D4] border border-[#C5A265]/35 font-mono text-[0.88em] text-[#5C4426]",
    );
  } else {
    style.color = run.color ?? roleStyle.color;
    if (run.bold || roleStyle.bold) {
      style.fontWeight = 600;
    }
    if (run.italic || roleStyle.italic) {
      style.fontStyle = "italic";
    }
    if (roleStyle.fontScale && Math.abs(roleStyle.fontScale - 1.0) > 0.005) {
      style.fontSize = `${roleStyle.fontScale}em`;
    }
    if (run.underline || roleStyle.underline) {
      classes.push(
        roleKey === "term"
          ? "underline decoration-dotted underline-offset-[4px]"
          : "underline decoration-[#C5A265]/80 underline-offset-[3px]",
      );
      if (roleKey === "term") {
        style.textDecorationColor = `${roleStyle.color}88`;
      }
    }
    if (roleStyle.subtleBg && !run.isHeadingLine) {
      classes.push("px-1 py-[1px] rounded-[4px]");
      style.backgroundColor = `${roleStyle.color}12`;
    }
  }

  if (run.strike) {
    classes.push("line-through opacity-70");
  }

  let children: React.ReactNode = textSlice;
  if (typeof freshStartInSlice === "number" && freshStartInSlice < textSlice.length) {
    const settled = textSlice.slice(0, Math.max(0, freshStartInSlice));
    const fresh = textSlice.slice(Math.max(0, freshStartInSlice));
    const tokens: React.ReactNode[] = [];
    for (let i = 0; i < fresh.length; i += 3) {
      tokens.push(
        <span key={`${keyPrefix}-f-${i}`} className="theater-ink-token">
          {fresh.slice(i, i + 3)}
        </span>,
      );
    }
    children = (
      <>
        {settled}
        {tokens}
      </>
    );
  }

  // Standalone `【...】` scene / location header banner
  if (run.isHeadingLine) {
    return (
      <span
        key={keyPrefix}
        className="my-2 flex items-center gap-2 text-[0.92em] tracking-[0.06em]"
        style={{
          color: run.color ?? roleStyle.color,
          fontWeight: roleStyle.bold ? 600 : 500,
          fontStyle: roleStyle.italic ? "italic" : undefined,
        }}
      >
        <span
          aria-hidden="true"
          className="h-px w-4 shrink-0"
          style={{ backgroundColor: `${roleStyle.color}55` }}
        />
        <span
          className="rounded-[4px] px-1.5 py-0.5"
          style={roleStyle.subtleBg ? { backgroundColor: `${roleStyle.color}12` } : undefined}
        >
          {children}
        </span>
        <span
          aria-hidden="true"
          className="h-px flex-1"
          style={{ backgroundColor: `${roleStyle.color}28` }}
        />
      </span>
    );
  }

  // Worldbook inline gloss with sunlit parchment hover margin-note popover
  if (run.worldbookGloss && typography.worldbookGlossEnabled) {
    const gloss = run.worldbookGloss;
    const glossColor = typography.worldbookGlossColor || "#2C4170";
    const snippet =
      gloss.content.length > 180 ? `${gloss.content.slice(0, 180)}……` : gloss.content;
    return (
      <span
        key={keyPrefix}
        className={`group/wb relative inline cursor-help underline decoration-dotted underline-offset-[4px] ${classes.join(" ")}`}
        style={{
          ...style,
          textDecorationColor: `${glossColor}99`,
        }}
      >
        {children}
        <span
          role="tooltip"
          className="pointer-events-none hidden absolute bottom-full left-1/2 z-50 mb-1.5 w-[260px] -translate-x-1/2 rounded-[8px] border border-[#C8B289] bg-[#FBF6EA] p-2.5 text-left not-italic font-normal leading-relaxed text-[#2F2418] shadow-[0_10px_28px_rgba(68,50,30,0.22)] group-hover/wb:block"
          style={{ fontSize: "12px" }}
        >
          <span className="mb-1 flex items-center justify-between gap-2 border-b border-[#E3D3B3] pb-1">
            <span className="truncate font-semibold" style={{ color: glossColor }}>
              {gloss.entryName}
            </span>
            <span className="shrink-0 text-[10px] text-[#8E7757]">
              {gloss.worldbookName}
            </span>
          </span>
          <span className="block whitespace-pre-wrap text-[11.5px] text-[#473828]">
            {snippet}
          </span>
        </span>
      </span>
    );
  }

  return (
    <span key={keyPrefix} className={classes.length > 0 ? classes.join(" ") : undefined} style={style}>
      {children}
    </span>
  );
}
