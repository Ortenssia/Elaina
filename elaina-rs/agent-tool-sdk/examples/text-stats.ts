import { runPlugin } from "../src/index.js";

await runPlugin({
  id: "text_stats",
  tools: {
    "capability.ts_text_stats": ({ payload }) => {
      const text = payload !== null && typeof payload === "object" && !Array.isArray(payload)
        ? payload.text : undefined;
      if (typeof text !== "string" || Array.from(text).length > 10000) {
        throw new Error("text must be a string of at most 10000 Unicode code points");
      }
      return {
        payload: {
          status: "succeeded",
          characters: Array.from(text).length,
          non_whitespace_characters: Array.from(text.replace(/\s/gu, "")).length,
          lines: text.length === 0 ? 0 : text.split(/\r\n|\r|\n/u).length,
        },
      };
    },
  },
});
