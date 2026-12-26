import {
  cleanTheaterTextForSpeech,
  expandLegacyAngleMacros,
  extractTheaterNativeSparks,
  extractTheaterThinkingBlocks,
  NATIVE_SPARKS_BLOCK_RE,
  stripLeakedProtocolTokens,
  stripRawVariableUpdateBlocks,
  stripScriptCgTags,
} from "./theaterRichText";

export {
  cleanTheaterTextForSpeech,
  expandLegacyAngleMacros,
  extractTheaterNativeSparks,
  extractTheaterThinkingBlocks,
  NATIVE_SPARKS_BLOCK_RE,
  stripLeakedProtocolTokens,
  stripRawVariableUpdateBlocks,
  stripScriptCgTags,
};

export interface SanitizedTheaterTextResult {
  prose: string;
  thinkingText?: string;
  nativeSparks: string[];
}

/**
 * Single TypeScript entrypoint for stripping leaked LLM protocol tokens (DeepSeek DSML,
 * `<tool_call>`, `<function_calls>`, `<antml:...>`, `<|im_end|>`, `<|eot_id|>`),
 * MVU/MemoryTable blocks (`<*UpdateVariable*>`, `<*JSONPatch*>`, `<MemoryTableUpdate>`),
 * thinking/CoT wrappers (including orphan leading `...reasoning...</think>`), and
 * optionally expanding legacy `<user>`/`<char>` macros + harvesting `<Option_List>` sparks.
 */
export function sanitizeTheaterProtocolOutput(
  rawText: string,
  options?: {
    userName?: string;
    charName?: string;
    stripVariableUpdates?: boolean;
    harvestNativeSparks?: boolean;
  },
): SanitizedTheaterTextResult {
  if (!rawText) {
    return { prose: "", nativeSparks: [] };
  }
  const split = extractTheaterThinkingBlocks(rawText);
  let prose = split.prose;
  if (options?.stripVariableUpdates !== false) {
    prose = stripRawVariableUpdateBlocks(prose);
  } else {
    prose = stripLeakedProtocolTokens(prose);
  }
  if (options?.userName || options?.charName) {
    prose = expandLegacyAngleMacros(prose, options.userName, options.charName);
  }
  const nativeSparks =
    options?.harvestNativeSparks === true ? extractTheaterNativeSparks(prose) : [];
  return {
    prose,
    ...(split.thinkingText ? { thinkingText: split.thinkingText } : {}),
    nativeSparks,
  };
}
