import { describe, expect, it } from "vitest";

import { NO_SALARY_CHANGE, salaryChangeOf } from "../api/salary-change";
import {
  changedMonthsToast,
  paidListAsText,
  paymentsOfMonthHref,
  startsHelperText,
  startsLatestMonth,
  startsMessage,
} from "./salary-change";

const TODAY = "2026-10";
const nb = (text: string) => text.replace(/R\$ /g, "R$\u00a0");

describe("startsMessage", () => {
  it("accepts a past month, the current one and the next one", () => {
    expect(startsMessage("2020-01", TODAY)).toBeNull();
    expect(startsMessage("2026-10", TODAY)).toBeNull();
    expect(startsMessage("2026-11", TODAY)).toBeNull();
    expect(startsLatestMonth("2026-12")).toBe("2027-01");
  });

  it("refuses a month after the next one with AC-46's text, empty and partial ones with the field's", () => {
    expect(startsMessage("2026-12", TODAY)).toBe("A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.");
    expect(startsMessage("", TODAY)).toBe("Informe o mês.");
    expect(startsMessage("13/20", TODAY)).toBe("Mês inválido. Use mm/aaaa.");
  });
});

describe("texts", () => {
  it("writes the helper from the typed month, or from today while it is not valid", () => {
    expect(startsHelperText("2026-12", TODAY)).toBe("Mês de referência: o mês trabalhado. O salário de 12/2026 vence em janeiro.");
    expect(startsHelperText("", TODAY)).toBe("Mês de referência: o mês trabalhado. O salário de 10/2026 vence em novembro.");
  });

  it("counts the months of the toast once there are more than three", () => {
    expect(changedMonthsToast([], 1000)).toBe("Alterações salvas.");
    expect(changedMonthsToast(["10/2026", "11/2026", "12/2026"], 270000)).toBe(nb("Alterações salvas. Salário de 10/2026, 11/2026 e 12/2026 passa para R$ 2.700,00."));
    expect(changedMonthsToast(["1", "2", "3", "4"], 270000)).toBe(nb("Alterações salvas. Salário de 4 meses passa para R$ 2.700,00."));
  });

  it("builds the month's payments link from either month format", () => {
    expect(paymentsOfMonthHref("p1", "2026-10")).toBe("/financeiro/pagamentos-a-funcionarios?funcionario=p1&periodo=personalizado&mes_de=2026-10&mes_ate=2026-10");
    expect(paymentsOfMonthHref("p1", "10/2026")).toContain("mes_de=2026-10&mes_ate=2026-10");
  });

  it("copies the title, the lines, the total and the note", () => {
    const text = paidListAsText("Descrição.", {
      months: [{ reference_month: "10/2026", paid_amount: 250000, missing_amount: 20000, several_salaries: false }],
      total_missing: 20000,
    });
    expect(text).toBe(
      nb(
        "Meses já pagos com o valor antigo\nDescrição.\n- Salário 10/2026: pago R$ 2.500,00 · faltam R$ 200,00\nDiferença total: R$ 200,00\nNada foi lançado. Se quiser pagar a diferença, registre um pagamento ao funcionário.",
      ),
    );
  });
});

describe("salaryChangeOf", () => {
  const paid = { months: [{ reference_month: "2026-10", paid_amount: 1, missing_amount: 2, several_salaries: false }], total_missing: 2 };

  it("reads the answer from the employee or from the body, one place", () => {
    expect(salaryChangeOf({ data: { amount_changed_months: ["10/2026"], paid_at_old_amount: paid } })).toEqual({
      changedMonths: ["10/2026"],
      paidAtOldAmount: paid,
    });
    expect(salaryChangeOf({ data: {}, amount_changed_months: ["11/2026"], paid_at_old_amount: paid }).changedMonths).toEqual(["11/2026"]);
  });

  it("treats null, an empty list and a missing field as no change", () => {
    expect(salaryChangeOf({ data: { paid_at_old_amount: null, amount_changed_months: null } })).toEqual(NO_SALARY_CHANGE);
    expect(salaryChangeOf({ data: { paid_at_old_amount: { months: [], total_missing: 0 } } }).paidAtOldAmount).toBeNull();
    expect(salaryChangeOf({ data: {} })).toEqual(NO_SALARY_CHANGE);
    expect(salaryChangeOf(null)).toEqual(NO_SALARY_CHANGE);
  });
});
