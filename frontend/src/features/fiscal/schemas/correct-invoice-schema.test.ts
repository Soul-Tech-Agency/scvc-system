import { describe, expect, it } from "vitest";

import { plainText } from "../lib/sefaz-text";
import { CORRECTION_MESSAGE, correctInvoiceSchema } from "./correct-invoice-schema";

const parse = (text: string) => correctInvoiceSchema.safeParse({ text });

describe("correctInvoiceSchema", () => {
  it("takes 15 to 1,000 characters after trimming", () => {
    expect(parse(`  ${"a".repeat(15)}  `).data).toEqual({ text: "a".repeat(15) });
    expect(parse("é".repeat(1_000)).success).toBe(true);
  });

  it.each([
    ["short", "a".repeat(14)],
    ["long", "a".repeat(1_001)],
    ["with a line break", "Placa correta ABC1D23\nTransportadora Boa Viagem"],
    ["with a tab", "Placa correta\tABC1D23"],
  ])("refuses a text that is %s", (_, text) => {
    expect(parse(text).error?.issues.map((issue) => issue.message)).toEqual([CORRECTION_MESSAGE]);
  });

  it.each([
    ["€", "€"],
    ["😀", "😀"],
    ["“", "“"],
    ["\u200b", "U+200B"],
    ["a\u0303", "U+0303"],
  ])("names the character %s that SEFAZ does not accept", (character, named) => {
    expect(parse(`Placa correta ${character} ABC1D23`).error?.issues.map((issue) => issue.message)).toEqual([
      `A correção tem um caractere que a SEFAZ não aceita: ${named}. Troque ou apague.`,
    ]);
  });

  it("writes the quotes, dashes and ellipsis of a word processor as plain ones", () => {
    const plain = plainText("“São João” – d’água… 1‑2 a\u0303");

    expect(plain).toBe("\"São João\" - d'água... 1-2 ã");
    expect(parse(plain).success).toBe(true);
    expect(plainText("Preço €")).toBe("Preço €");
  });
});
