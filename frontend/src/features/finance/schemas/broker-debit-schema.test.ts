import { describe, expect, it } from "vitest";

import { addDays, todayInBrasilia } from "@/lib/period";

import { confirmDebitSchema, declineDebitSchema } from "./broker-debit-schema";

const today = todayInBrasilia();

describe("confirmDebitSchema", () => {
  it.each([
    ["", "Informe o vencimento."],
    ["99/99/2026", "Data inválida. Use dd/mm/aaaa."],
    [addDays(today, -1), "O vencimento não pode ser antes de hoje."],
  ])("refuses the due date %j", (due_on, message) => {
    expect(confirmDebitSchema.safeParse({ due_on }).error?.issues[0]?.message).toBe(message);
  });

  it("takes today and any day after it", () => {
    expect(confirmDebitSchema.parse({ due_on: today })).toEqual({ due_on: today });
    expect(confirmDebitSchema.parse({ due_on: addDays(today, 400) })).toEqual({ due_on: addDays(today, 400) });
  });
});

describe("declineDebitSchema", () => {
  it.each([
    ["  errada  ", "Escreva o motivo da recusa (pelo menos 10 caracteres)."],
    ["a".repeat(201), "Use no máximo 200 caracteres."],
  ])("refuses the reason %j", (reason, message) => {
    expect(declineDebitSchema.safeParse({ reason }).error?.issues[0]?.message).toBe(message);
  });

  it("sends the reason without the spaces around it", () => {
    expect(declineDebitSchema.parse({ reason: " Combinado com ele. " })).toEqual({ reason: "Combinado com ele." });
  });
});
