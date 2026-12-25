import { describe, expect, it } from "vitest";

import type { MetricLeaf } from "../../api/types";
import { BALANCE } from "../../test/dashboard-factories";
import { parseFormula } from "./parse";
import { tokenize, type FormulaText } from "./tokens";
import { typingAt } from "./typing";

const FIGURE = BALANCE as MetricLeaf;

describe("typingAt", () => {
  it.each<[string, FormulaText, number, string, number, number]>([
    ["a word", "=sal", 4, "sal", 1, 4],
    ["the middle of a word", "=saldo+2", 3, "sa", 1, 6],
    ["several words", "=2*saldo das", 12, "saldo das", 3, 12],
    ["a space after a word", "=saldo ", 7, "saldo", 1, 7],
    ["an open bracket", "=[Sal+10", 5, "Sal", 1, 5],
    ["a bracket alone", "=[", 2, "", 1, 2],
    ["a closed bracket", "=[Saldo]+1", 4, "Sa", 1, 8],
    ["the place after a closed bracket", "=[Saldo]", 8, "", 8, 8],
    ["a word after a figure", ["=", FIGURE, "+pag"], 6, "pag", 3, 6],
    ["the place after a figure", ["=", FIGURE], 2, "", 2, 2],
    ["the place after an operation", "=2+", 3, "", 3, 3],
    ["the place before the equals sign", "=2", 0, "", 1, 1],
    ["an empty text", "", 0, "", 0, 0],
  ])("finds %s", (_, text, cursor, query, start, end) => {
    expect(typingAt(text, cursor)).toEqual({ query, start, end });
  });
});

describe("tokenize", () => {
  it("keeps the place of every token, and a pasted placeholder is not a figure", () => {
    expect(tokenize(["= 1,", FIGURE, "\uFFFC"]).map(({ kind, start, end }) => [kind, start, end])).toEqual([
      ["start", 0, 1],
      ["number", 2, 4],
      ["figure", 4, 5],
      ["symbol", 5, 6],
    ]);
  });

  it.each(["1+", "(", "[", "-", "a ", " ", "1", "a", '"', "😀"])("reads a very long text of %j in linear time", (part) => {
    const text = part.repeat(200_000);
    const startedAt = performance.now();
    expect(parseFormula(text).ok).toBe(false);
    typingAt(text, text.length);
    expect(performance.now() - startedAt).toBeLessThan(5000);
  });
});
