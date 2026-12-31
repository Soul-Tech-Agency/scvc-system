import { describe, expect, it } from "vitest";

import { aCompanyWithdrawal, sacks } from "../test/factories";
import { answeredText, companyWithdrawalText, companyWithdrawalsTotalText, purposeText } from "./company-withdrawals";

const plain = (text: string | null) => text?.replace(/\s/g, " ");

describe("company withdrawals", () => {
  it("names a withdrawal by what left and when", () => {
    expect(plain(companyWithdrawalText(aCompanyWithdrawal()))).toBe("40,00 sc de Milho, saída de 05/10/2026");
    expect(plain(companyWithdrawalText(aCompanyWithdrawal({ product_name: null })))).toBe(
      "40,00 sc, saída de 05/10/2026",
    );
  });

  it("says what the grain left for, and shows a purpose it doesn't know as it came", () => {
    expect(["own_use", "donation", "sample", "other", "outra_coisa"].map(purposeText)).toEqual([
      "Uso próprio",
      "Doação",
      "Amostra",
      "Outro",
      "outra_coisa",
    ]);
  });

  it("says who answered only when the server tells it", () => {
    expect(answeredText(aCompanyWithdrawal())).toBe("Respondida por Ana em 06/10/2026");
    expect(answeredText(aCompanyWithdrawal({ answered_by_name: null }))).toBe("Respondida em 06/10/2026");
    expect(answeredText(aCompanyWithdrawal({ answered_by_name: null, answered_at: null }))).toBeNull();
  });

  it("adds the cost to the total only for who sees it, and says what has no price", () => {
    const totals = { quantity: sacks(52), cost: 472_000, quantity_without_cost: 0 };
    expect(plain(companyWithdrawalsTotalText(totals, false))).toBe("Total: 52,00 sc");
    expect(plain(companyWithdrawalsTotalText(totals, true))).toBe("Total: 52,00 sc · R$ 4.720,00");
    expect(plain(companyWithdrawalsTotalText({ ...totals, quantity_without_cost: sacks(12) }, true))).toBe(
      "Total: 52,00 sc · R$ 4.720,00 (12,00 sc sem compras com preço)",
    );
    expect(plain(companyWithdrawalsTotalText({ ...totals, cost: null, quantity_without_cost: sacks(52) }, true))).toBe(
      "Total: 52,00 sc · sem compras com preço",
    );
    expect(plain(companyWithdrawalsTotalText({ quantity: 0, cost: null, quantity_without_cost: 0 }, true))).toBe(
      "Total: 0,00 sc",
    );
  });
});
