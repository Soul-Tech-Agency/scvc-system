import { normalizeSearch } from "@/lib/normalize-search";

import type { Comparator, FigureLeaf } from "../../api/types";
import type { Operation } from "../rows";

export type FormulaPiece = string | FigureLeaf;
export type FormulaText = string | readonly FormulaPiece[];
export type Place = { start: number; end: number };

type TextKind = "start" | "number" | "name" | "word" | "open" | "close" | "separator" | "symbol";
export type Token = Place & { text: string } & (
    | { kind: TextKind }
    | { kind: "operator"; op: Operation }
    | { kind: "comparison"; cmp: Comparator }
    | { kind: "figure"; leaf: FigureLeaf }
  );

export const FIGURE_CHARACTER = "\uFFFC";
const TOKEN =
  /\s+|([\d.,]+)|(\[[^[\]\uFFFC]*\]?)|(\p{L}[\p{L}\p{M}\p{N}_]*(?:[ \u00a0]+\p{L}[\p{L}\p{M}\p{N}_]*)*)|([-−–+*×/÷])|(\()|(\))|(<=|>=|<>|[<>=])|(;)|([^])/gu;
const KINDS = ["number", "name", "word", "operator", "open", "close", "comparison", "separator", "symbol"] as const;
const OPERATORS: Record<string, Operation> = {
  "+": "add",
  "-": "sub",
  "−": "sub",
  "–": "sub",
  "*": "mul",
  "×": "mul",
  "/": "div",
  "÷": "div",
};

const COMPARATORS: Record<string, Comparator> = { "=": "eq", "<>": "ne", "<": "lt", "<=": "le", ">": "gt", ">=": "ge" };

export function tokenize(text: FormulaText): Token[] {
  const figures = new Map<number, FigureLeaf>();
  let length = 0;
  const source = (typeof text === "string" ? [text] : text)
    .map((piece) => {
      const part = typeof piece === "string" ? piece : FIGURE_CHARACTER;
      if (typeof piece !== "string") figures.set(length, piece);
      length += part.length;
      return part;
    })
    .join("");
  const tokens: Token[] = [];
  for (const match of source.matchAll(TOKEN)) {
    const kind = KINDS.find((_, index) => match[index + 1] !== undefined);
    if (!kind) continue;
    const place = { start: match.index, end: match.index + match[0].length, text: match[0] };
    const leaf = figures.get(place.start);
    if (leaf) tokens.push({ ...place, kind: "figure", leaf });
    else if (kind === "operator") tokens.push({ ...place, kind: "operator", op: OPERATORS[place.text] });
    else if (tokens.length === 0 && place.text === "=") tokens.push({ ...place, kind: "start" });
    else if (kind === "comparison") tokens.push({ ...place, kind, cmp: COMPARATORS[place.text] });
    else tokens.push({ ...place, kind });
  }
  return tokens;
}

export function cleanText(text: string): string {
  return text.replace(/[\p{Cf}\uFFFC]/gu, "").replace(/[\p{Cc}\s]+/gu, " ");
}

export function nameInBrackets(name: string): string {
  return cleanText(name).replace(/\[/g, "(").replace(/\]/g, ")").trim();
}

export function plainName(name: string): string {
  return normalizeSearch(nameInBrackets(name)).replace(/^card\s*:\s*/, "card: ");
}

export function isClosedName(token: Token): boolean {
  return token.kind === "name" && token.text.endsWith("]");
}

export function nameIn(token: Token): string {
  return token.kind === "name" ? token.text.replace(/^\[|\]$/g, "").trim() : token.text;
}
