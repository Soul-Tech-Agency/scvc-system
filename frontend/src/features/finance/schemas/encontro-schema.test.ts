import { describe, expect, it } from "vitest";

import { encontroSchema, type EncontroFormInput } from "./encontro-schema";

const LIMITS = { today: "2026-12-16", floor: "2026-09-23", maxAmount: 4_918_500 };
const schema = encontroSchema(() => LIMITS);

function input(overrides: Partial<EncontroFormInput> = {}): EncontroFormInput {
  return { installment: "1", candidate: "r:1", amount: 4_918_500, date: "2026-09-25", reason: "Acordo", ...overrides };
}

function messages(values: EncontroFormInput): Record<string, string> {
  const result = schema.safeParse(values);
  if (result.success) return {};
  return Object.fromEntries(result.error.issues.map((issue) => [String(issue.path[0]), issue.message]));
}

describe("encontro form schema", () => {
  it("accepts the floor date itself and trims the reason", () => {
    const result = schema.safeParse(input({ date: "2026-09-23", reason: "  Acordo  " }));
    expect(result.success && result.data).toEqual({
      installment: 1,
      candidate: "r:1",
      amount: 4_918_500,
      settled_on: "2026-09-23",
      reason: "Acordo",
    });
  });

  it("refuses the day before the floor and a future date", () => {
    expect(messages(input({ date: "2026-09-22" })).date).toBe("A data do acordo não pode ser antes da emissão das contas.");
    expect(messages(input({ date: "2026-12-17" })).date).toBe("A data do acordo não pode ser depois de hoje.");
    expect(messages(input({ date: "" })).date).toBe("Informe a data do acordo.");
  });

  it("refuses an amount of zero or above the smaller open amount", () => {
    expect(messages(input({ amount: 0 })).amount).toBe("Informe um valor maior que zero.");
    expect(messages(input({ amount: 4_918_501 })).amount).toBe("O valor passa do que está em aberto em uma das contas.");
    expect(messages(input({ amount: null })).amount).toBe("Informe o valor.");
  });

  it("needs a candidate and a reason of at most 200 characters", () => {
    const issues = messages(input({ candidate: "", reason: "   " }));
    expect(issues.candidate).toBe("Escolha a conta.");
    expect(issues.reason).toBe("Informe o motivo do encontro de contas.");
    expect(messages(input({ reason: "a".repeat(201) })).reason).toBe("Use no máximo 200 caracteres.");
  });
});
