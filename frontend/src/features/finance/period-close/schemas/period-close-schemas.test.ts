import { describe, expect, it } from "vitest";

import { closeSettingsSchema, reasonSchema, statementBalanceSchema, statementUploadSchema } from "./period-close-schemas";

const REASON_MESSAGE = "O motivo precisa ter de 10 a 200 caracteres.";

describe("reasonSchema", () => {
  it("trims and accepts 10 to 200 characters", () => {
    expect(reasonSchema.parse({ reason: "  Nota atrasada de julho.  " })).toEqual({ reason: "Nota atrasada de julho." });
  });

  it("refuses short, long and control characters with one message", () => {
    for (const reason of ["curto", "x".repeat(201), "Nota atrasada\nde julho", "Nota atrasada\u202Ede julho", "Nota atrasada\u2028de julho", "Nota atrasada\u2029de julho"]) {
      const result = reasonSchema.safeParse({ reason });
      expect(result.success).toBe(false);
      expect(result.error?.issues[0]?.message).toBe(REASON_MESSAGE);
    }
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
