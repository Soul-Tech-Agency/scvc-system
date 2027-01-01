import { describe, expect, it } from "vitest";

import { closeSettingsSchema, reasonSchema, statementBalanceSchema, statementUploadSchema } from "./period-close-schemas";

describe("reasonSchema", () => {
  it("trims and accepts 10 to 5,000 characters", () => {
    expect(reasonSchema.parse({ reason: "  Nota atrasada de julho.  " })).toEqual({ reason: "Nota atrasada de julho." });
    expect(reasonSchema.safeParse({ reason: "😀".repeat(5_000) }).success).toBe(true);
  });

  it.each([
    ["curto", "O motivo precisa ter pelo menos 10 caracteres."],
    ["x".repeat(5_001), "O motivo é grande demais para guardar."],
    ["Nota atrasada\nde julho", "O motivo tem caracteres inválidos."],
    ["Nota atrasada\u202Ede julho", "O motivo tem caracteres inválidos."],
    ["Nota atrasada\u2028de julho", "O motivo tem caracteres inválidos."],
    ["Nota atrasada\u2029de julho", "O motivo tem caracteres inválidos."],
  ])("refuses each kind of wrong reason with the API's message (%#)", (reason, message) => {
    expect(reasonSchema.safeParse({ reason }).error?.issues[0]?.message).toBe(message);
  });
});

describe("statementUploadSchema", () => {
  it("asks for the file", () => {
    expect(statementUploadSchema.safeParse({ file: null }).error?.issues[0]?.message).toBe("Escolha o arquivo do extrato.");
    expect(statementUploadSchema.safeParse({ file: new File(["x"], "extrato.ofx") }).success).toBe(true);
  });
});

describe("statementBalanceSchema", () => {
  it("asks for the balance and accepts zero", () => {
    expect(statementBalanceSchema.safeParse({ balance_cents: null }).error?.issues[0]?.message).toBe("Informe o saldo do extrato.");
    expect(statementBalanceSchema.parse({ balance_cents: 0 })).toEqual({ balance_cents: 0 });
  });
});

describe("closeSettingsSchema", () => {
  it("leaves the first month optional (m2)", () => {
    expect(closeSettingsSchema.parse({ statement_mode: "without_statement", first_close_month: "" })).toEqual({
      statement_mode: "without_statement",
      first_close_month: undefined,
    });
    expect(closeSettingsSchema.parse({ statement_mode: "with_statement", first_close_month: "2026-07" }).first_close_month).toBe(
      "2026-07",
    );
  });

  it("asks for the mode and a valid month", () => {
    expect(closeSettingsSchema.safeParse({ statement_mode: "", first_close_month: "2026-07" }).error?.issues[0]?.message).toBe(
      "Escolha como a conta é conferida.",
    );
    expect(
      closeSettingsSchema.safeParse({ statement_mode: "with_statement", first_close_month: "13/2026" }).error?.issues[0]?.message,
    ).toBe("Mês inválido. Use mm/aaaa.");
  });
});
