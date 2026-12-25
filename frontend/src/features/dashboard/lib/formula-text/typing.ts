import { isClosedName, tokenize, type FormulaText, type Place } from "./tokens";

export type Typing = Place & { query: string };

export function typingAt(text: FormulaText, cursor: number): Typing {
  const tokens = tokenize(text);
  const token = tokens.findLast(({ start }) => start < cursor);
  const typed = token?.text.slice(0, cursor - token.start) ?? "";
  if (token?.kind === "word") return { query: typed, start: token.start, end: Math.max(token.end, cursor) };
  if (token?.kind === "name" && !(isClosedName(token) && cursor >= token.end)) {
    return { query: typed.slice(1).trimStart(), start: token.start, end: isClosedName(token) ? token.end : cursor };
  }
  const place = tokens[0]?.kind === "start" ? Math.max(cursor, tokens[0].end) : cursor;
  return { query: "", start: place, end: place };
}
