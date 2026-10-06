/** An `@` query being typed in the composer. */
export interface StardustMention {
  /** Index of the `@`. */
  start: number;
  /** The text between the `@` and the caret. */
  query: string;
}

/**
 * The `@` query that ends at the caret: an `@` at the start of the input or
 * after whitespace, followed by anything but whitespace or another `@`. An
 * `@` inside a word, such as in an e-mail address, is plain text.
 */
export const findStardustMention = (text: string, caret: number): StardustMention | null => {
  const match = /(?:^|\s)@([^\s@]*)$/u.exec(text.slice(0, caret));
  return match ? { start: caret - match[1].length - 1, query: match[1] } : null;
};

/** The input without a chosen mention; the caret goes where the `@` was. */
export const removeStardustMention = (text: string, mention: StardustMention, caret: number) =>
  ({ text: text.slice(0, mention.start) + text.slice(caret), caret: mention.start });

/** The input with an `@` inserted at the caret, after a space when the caret follows a word. */
export const insertStardustMention = (text: string, caret: number) => {
  const marker = caret > 0 && !/\s/u.test(text[caret - 1]) ? " @" : "@";
  return { text: text.slice(0, caret) + marker + text.slice(caret), caret: caret + marker.length };
};
