import { describe, expect, it } from "vitest";

import { coverEntrySchema, coverExceedsMessage } from "./cover-entry-schema";

const nb = (text: string) => text.replace(/ /g, " ");
const message = (quantity: number, remaining: number) =>
  nb(coverExceedsMessage(quantity, remaining, "Soja", "Soja 2025/26"));

describe("coverExceedsMessage against the backend's answers (inventory register.rs, a5e29274)", () => {
  it("rounds the entry to the nearest hundredth and the cap down, as the API does", () => {
    expect(message(24_414_300, 24_413_700)).toBe(
      "A entrada de 406,91 sc passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 406,89 sc. Lance no máximo 406,89 sc.",
    );
  });

  it("writes the plain case in sacas", () => {
    expect(message(24_474_000, 24_414_000)).toBe(
      "A entrada de 407,90 sc passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 406,90 sc. Lance no máximo 406,90 sc.",
    );
  });

  it.fails("DEFECT: writes both in kg with three decimals, as the API does, when the excess is below a hundredth of a saca", () => {
    expect(message(24_414_000, 24_413_700)).toBe(
      "A entrada de 24.414,000 kg passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 24.413,700 kg. Lance no máximo 24.413,700 kg.",
    );
  });
});

describe("coverEntrySchema, the cap as the form blocks it", () => {
  const schema = coverEntrySchema({ remaining: 24_414_130, productName: "Soja", harvestName: "Soja 2025/26" });

  it("blocks a quantity above the cap with the API's text under the quantity", () => {
    const result = schema.safeParse({ quantity: 24_474_130, reason: "Motivo" });
    expect(result.success).toBe(false);
    expect(nb(result.error?.issues[0]?.message ?? "")).toBe(
      "A entrada de 407,90 sc passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 406,90 sc. Lance no máximo 406,90 sc.",
    );
  });

  it("asks for the quantity when it is empty and a value above zero when it is zero", () => {
    const empty = schema.safeParse({ quantity: null, reason: "Motivo" });
    const zero = schema.safeParse({ quantity: 0, reason: "Motivo" });
    expect(empty.error?.issues[0]?.message).toBe("Informe a quantidade.");
    expect(zero.error?.issues[0]?.message).toBe("Informe um valor maior que zero.");
  });
});
