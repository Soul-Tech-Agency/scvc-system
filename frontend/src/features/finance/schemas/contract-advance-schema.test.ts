import { describe, expect, it } from "vitest";

import { addDays, todayInBrasilia } from "@/lib/period";

import { contractAdvanceSchema, type ContractAdvanceInput } from "./contract-advance-schema";

const typed: ContractAdvanceInput = { amount: 2_000_000, date: "2026-03-05", account: "a1", notes: "" };

function messages(changes: Partial<ContractAdvanceInput>) {
  const result = contractAdvanceSchema.safeParse({ ...typed, ...changes });
  return result.success ? {} : Object.fromEntries(result.error.issues.map((issue) => [issue.path[0], issue.message]));
}

describe("contractAdvanceSchema", () => {
  it("asks for the value, the date and the account, and never for the note", () => {
    expect(messages({ amount: null, date: "", account: null })).toEqual({
      amount: "Informe o valor.",
      date: "Informe a data.",
      account: "Escolha a conta.",
    });
    expect(messages({})).toEqual({});
  });

  it("refuses zero, a date after today and a note above 10,000 characters", () => {
    expect(messages({ amount: 0, date: addDays(todayInBrasilia(), 1), notes: "a".repeat(10_001) })).toEqual({
      amount: "Informe um valor maior que zero.",
      date: "A data não pode ser depois de hoje.",
      notes: "Use no máximo 10.000 caracteres.",
    });
    expect(messages({ date: todayInBrasilia(), notes: "a".repeat(10_000) })).toEqual({});
  });

  it("sends the note in one line, because the API refuses a line break", () => {
    expect(contractAdvanceSchema.parse({ ...typed, notes: "  Sinal da safra\n\nPago no Pix " }).notes).toBe(
      "Sinal da safra Pago no Pix",
    );
  });
});
