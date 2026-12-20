import { describe, expect, it } from "vitest";

import { coverEntryBody } from "../api/cover-entry";
import { coverEntrySchema, coverExceedsMessage, coverReason } from "./cover-entry-schema";

const limits = { remaining: 24_414_130, productName: "Milho", harvestName: "Milho safrinha 2026" };

describe("cover entry schema (#145, ADR 0052 A7.1 R3)", () => {
  it("rounds the remaining down to 0,01 sc", () => {
    expect(coverExceedsMessage(30_000_000, 24_414_130, "Milho", "Milho safrinha 2026")).toBe(
      "A entrada de 500,00 sc passa do que falta cobrir do saldo negativo de Milho na safra Milho safrinha 2026: 406,90 sc. Lance no máximo 406,90 sc.",
    );
    expect(coverExceedsMessage(61_000_000, 60_599_000, "Milho", "M")).toContain("Lance no máximo 1.009,98 sc.");
  });

  it("shows both figures in kg when the excess is below 0,01 sc", () => {
    expect(coverExceedsMessage(24_414_500, 24_414_130, "Milho", "Milho safrinha 2026")).toBe(
      "A entrada de 24.414,500 kg passa do que falta cobrir do saldo negativo de Milho na safra Milho safrinha 2026: 24.414,130 kg. Lance no máximo 24.414,130 kg.",
    );
  });

  it("accepts the cap exactly, to the gram, and refuses an entry above it with the cap's text", () => {
    const schema = coverEntrySchema({ ...limits, remaining: 24_414_001 });
    expect(schema.safeParse({ quantity: 24_414_001, reason: "x" }).success).toBe(true);
    const above = schema.safeParse({ quantity: 24_414_010, reason: "x" });
    expect(above.success).toBe(false);
    expect(above.error?.issues[0]?.message).toBe(
      "A entrada de 24.414,010\u00a0kg passa do que falta cobrir do saldo negativo de Milho na safra Milho safrinha 2026: 24.414,001\u00a0kg. Lance no máximo 24.414,001\u00a0kg.",
    );
  });

  it("turns runs of line breaks into one space and refuses an empty or long reason", () => {
    expect(coverReason(" a\n\n b\tc ")).toBe("a b c");
    const schema = coverEntrySchema(limits);
    expect(schema.safeParse({ quantity: 1_000, reason: " \n " }).success).toBe(false);
    expect(schema.safeParse({ quantity: 1_000, reason: "a".repeat(201) }).success).toBe(false);
    expect(schema.safeParse({ quantity: 1_000, reason: "a".repeat(200) }).success).toBe(true);
  });

  it("builds the body of the capped increase adjustment", () => {
    expect(
      coverEntryBody({ closingId: "cl1", productId: "m1", harvestId: "hm", quantity: 5, reason: "r" }),
    ).toEqual({
      kind: "adjustment",
      direction: "increase",
      reason: "r",
      lines: [{ product_id: "m1", owner_id: null, harvest_id: "hm", quantity: 5 }],
      covers_closing_id: "cl1",
    });
  });
});
