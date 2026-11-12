import { describe, expect, it } from "vitest";

import { periodDateParams } from "@/lib/period";

import {
  accountCountText,
  accountDetailText,
  accountKindLabel,
  bankText,
  categoryCountText,
  categoryKindLabel,
  transactionCountText,
  withdrawalCountText,
} from "./labels";
import { categoryTitlesPath, historyPath, statementPath, titlePath } from "./paths";
import { monthOf, monthPeriodQuery } from "./period";

describe("finance labels", () => {
  it("writes the bank details and the kind", () => {
    const bank = { bank_code: "748", branch: "0101", number: "12345-6" };
    expect(bankText(bank)).toBe("748 · Ag. 0101 · 12345-6");
    expect(bankText(null)).toBeNull();
    expect(accountDetailText({ kind: "bank", bank })).toBe("Banco 748 · Ag. 0101 · 12345-6");
    expect(accountDetailText({ kind: "cash", bank: null })).toBe("Caixa");
    expect(accountDetailText({ kind: "card", bank: null })).toBe("Cartão");
    expect(accountKindLabel("card")).toBe("Cartão");
    expect(accountKindLabel("bank")).toBe("Banco");
    expect(accountKindLabel("other")).toBe("other");
    expect(categoryKindLabel("income")).toBe("Receita");
    expect(categoryKindLabel("other")).toBe("other");
  });

  it("counts in singular and plural with the thousands separator", () => {
    expect(accountCountText(1)).toBe("1 conta");
    expect(accountCountText(3)).toBe("3 contas");
    expect(transactionCountText(1_234)).toBe("1.234 lançamentos");
    expect(categoryCountText(11)).toBe("11 categorias");
    expect(withdrawalCountText(1)).toBe("1 retirada");
  });
});

describe("finance paths", () => {
  it("links to the contas, the extrato, and the history", () => {
    expect(titlePath("t1", "out")).toBe("/financeiro/contas-a-pagar/t1");
    expect(titlePath("t1", "in")).toBe("/financeiro/contas-a-receber/t1");
    expect(statementPath("a1")).toBe("/financeiro/lancamentos?conta=a1");
    expect(historyPath("account", "a1")).toBe("/auditoria/alteracoes?entidade=account&registro=a1");
    expect(categoryTitlesPath("c1", "expense")).toBe(
      "/financeiro/contas-a-pagar?categoria=c1&situacao=todas",
    );
    expect(categoryTitlesPath("c1", "income")).toBe(
      "/financeiro/contas-a-receber?categoria=c1&situacao=todas",
    );
  });
});

describe("finance periods", () => {
  it("sends dates, not times, and nothing for the whole history", () => {
    expect(periodDateParams({ preset: "mes", from: null, to: null }, "2026-10-16")).toEqual({
      from: "2026-10-01",
      to: "2026-10-31",
    });
    expect(periodDateParams({ preset: "todos", from: null, to: null }, "2026-10-16")).toEqual({});
    expect(
      periodDateParams({ preset: "personalizado", from: "2026-09-01", to: "2026-09-15" }, "2026-10-16"),
    ).toEqual({ from: "2026-09-01", to: "2026-09-15" });
  });

  it("points the list at the month of a lançamento", () => {
    expect(monthOf("2026-02-10")).toEqual({ from: "2026-02-01", to: "2026-02-28" });
    expect(monthPeriodQuery("2026-10-02", "2026-10-16")).toBe("");
    expect(monthPeriodQuery("2026-09-30", "2026-10-16")).toBe(
      "periodo=personalizado&de=2026-09-01&ate=2026-09-30",
    );
  });
});
