import { describe, expect, it } from "vitest";

import { CHARGE_MESSAGES, chargeFormSchema, dueTooLateMessage, exceedsDebtMessage } from "./grain-debt-charge-schema";

const schema = chargeFormSchema({ open: 18_000_000, today: "2026-12-16" });

function issues(input: Parameters<typeof schema.safeParse>[0]): Record<string, string> {
  const result = schema.safeParse(input);
  if (result.success) return {};
  return Object.fromEntries(result.error.issues.map((issue) => [String(issue.path[0]), issue.message]));
}

function plain(text: string): string {
  return text.replace(/\u00a0/g, " ");
}

describe("chargeFormSchema", () => {
  it("accepts a valid charge and sends cents and grams", () => {
    const result = schema.safeParse({ quantity: 6_000_000, price: 6_000, due_on: "2026-12-16" });
    expect(result.success && result.data).toEqual({
      quantity: 6_000_000,
      price_per_sack: 6_000,
      due_on: "2026-12-16",
    });
  });

  it("requires a quantity, a price and a due date", () => {
    expect(issues({ quantity: null, price: null, due_on: "" })).toEqual({
      quantity: CHARGE_MESSAGES.quantity,
      price: CHARGE_MESSAGES.price,
      due_on: CHARGE_MESSAGES.due,
    });
  });

  it("refuses zero and more than the open debt", () => {
    expect(issues({ quantity: 0, price: 0, due_on: "2026-12-16" })).toEqual({
      quantity: CHARGE_MESSAGES.quantityPositive,
      price: CHARGE_MESSAGES.pricePositive,
    });
    expect(issues({ quantity: 18_000_600, price: 6_000, due_on: "2026-12-16" })).toEqual({
      quantity: exceedsDebtMessage(18_000_000),
    });
    expect(plain(exceedsDebtMessage(18_000_000))).toBe("A quantidade passa da dívida em aberto: 300,00 sc.");
  });

  it("keeps the due date between today and one year", () => {
    expect(issues({ quantity: 6_000_000, price: 6_000, due_on: "2026-12-15" })).toEqual({
      due_on: CHARGE_MESSAGES.dueBeforeToday,
    });
    expect(issues({ quantity: 6_000_000, price: 6_000, due_on: "2027-12-16" })).toEqual({});
    expect(issues({ quantity: 6_000_000, price: 6_000, due_on: "2027-12-17" })).toEqual({
      due_on: dueTooLateMessage("2027-12-16"),
    });
    expect(dueTooLateMessage("2027-12-16")).toBe("O vencimento passa de 1 ano. Escolha uma data até 16/12/2027.");
  });

  it("refuses a charge worth less than one cent under the price", () => {
    expect(issues({ quantity: 600, price: 1, due_on: "2026-12-16" })).toEqual({
      price: CHARGE_MESSAGES.valueTooSmall,
    });
    expect(issues({ quantity: 30_000, price: 1, due_on: "2026-12-16" })).toEqual({});
    expect(CHARGE_MESSAGES.valueTooSmall).toBe("O valor da cobrança fica abaixo de R$ 0,01. Aumente a quantidade ou o preço.");
  });

  it("passes the input's own message for a number it could not read", () => {
    expect(issues({ quantity: { invalid: "Use até 2 casas." }, price: 1, due_on: "2026-12-16" })).toEqual({
      quantity: "Use até 2 casas.",
    });
  });
});
