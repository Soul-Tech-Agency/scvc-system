import { describe, expect, it } from "vitest";

import {
  companyPaysFor,
  decimalOfThousandths,
  freightValue,
  measureInputText,
  parseMeasure,
  sanitizeMeasure,
  tonsOfKilograms,
} from "./freight";
import {
  divideInstallments,
  dueDateOrder,
  installmentsSum,
  nextInstallment,
  splitTotal,
  sumState,
} from "./installments";
import {
  createdByNotice,
  generatedTitleHint,
  inputPurchaseCountText,
  freightCountText,
  originWords,
  titleCountText,
  titleOriginLabel,
} from "./labels";
import { originPath, originTitlesPath, titleEditPath, titleHref, titleOriginPath } from "./paths";
import { unitCost } from "./unit-cost";

describe("parcelas", () => {
  it("splits a total in equal parcelas and gives the leftover cents to the first", () => {
    expect(splitTotal(1_000, 3)).toEqual([334, 333, 333]);
    expect(splitTotal(2_196_000, 3)).toEqual([732_000, 732_000, 732_000]);
  });

  it("divides into parcelas spaced by the interval from the first due date", () => {
    expect(divideInstallments({ total: 2_196_000, count: 3, intervalDays: 30, firstDueOn: "2026-11-10" })).toEqual([
      { due_on: "2026-11-10", amount: 732_000 },
      { due_on: "2026-12-10", amount: 732_000 },
      { due_on: "2027-01-09", amount: 732_000 },
    ]);
    expect(divideInstallments({ total: null, count: 2, intervalDays: 15, firstDueOn: "2026-11-01" })).toEqual([
      { due_on: "2026-11-01", amount: null },
      { due_on: "2026-11-16", amount: null },
    ]);
  });

  it("adds a parcela with what is missing, 30 days after the last due date", () => {
    const rows = [
      { due_on: "2026-12-10", amount: 700_000 },
      { due_on: "2026-11-10", amount: 700_000 },
    ];
    expect(nextInstallment(rows, 2_196_000, "2026-10-16")).toEqual({ due_on: "2027-01-09", amount: 796_000 });
    expect(nextInstallment(rows, 1_400_000, "2026-10-16")).toEqual({ due_on: "2027-01-09", amount: null });
    expect(nextInstallment([{ due_on: "", amount: null }], null, "2026-10-16")).toEqual({
      due_on: "2026-10-16",
      amount: null,
    });
  });

  it("sums only the valid amounts and says what is missing or over", () => {
    const rows = [
      { due_on: "2026-11-10", amount: 100 },
      { due_on: "2026-11-10", amount: { invalid: "Informe um valor de até R$ 100.000.000.000,00." } },
      { due_on: "2026-11-10", amount: null },
    ];
    expect(installmentsSum(rows)).toBe(100);
    expect(sumState(100, 100)).toEqual({ kind: "match" });
    expect(sumState(80, 100)).toEqual({ kind: "missing", difference: 20 });
    expect(sumState(150, 100)).toEqual({ kind: "over", difference: 50 });
    expect(sumState(150, null)).toEqual({ kind: "open" });
  });

  it("orders the rows by due date only when every date is valid, keeping ties in place", () => {
    expect(
      dueDateOrder([
        { due_on: "2026-12-10", amount: 1 },
        { due_on: "2026-11-10", amount: 2 },
        { due_on: "2026-12-10", amount: 3 },
      ]),
    ).toEqual([1, 0, 2]);
    expect(dueDateOrder([{ due_on: "2026-12-10", amount: 1 }, { due_on: "10/11", amount: 2 }])).toBeNull();
  });
});

describe("frete", () => {
  it("reads a typed measure with a comma, up to 3 decimals", () => {
    expect(parseMeasure("120,5")).toEqual({ status: "ok", thousandths: 120_500, decimal: "120.5" });
    expect(parseMeasure("18,000")).toEqual({ status: "ok", thousandths: 18_000, decimal: "18" });
    expect(parseMeasure("1.234,25")).toEqual({ status: "ok", thousandths: 1_234_250, decimal: "1234.25" });
    expect(parseMeasure("")).toEqual({ status: "empty" });
    expect(parseMeasure("0,000")).toEqual({ status: "zero" });
    expect(parseMeasure("1,2345")).toEqual({ status: "too-many-decimals" });
    expect(parseMeasure("1,2,3")).toEqual({ status: "invalid" });
    expect(sanitizeMeasure("12a,5,6")).toBe("12,56");
    expect(decimalOfThousandths(5)).toBe("0.005");
    expect(measureInputText("120.5")).toBe("120,5");
    expect(measureInputText(null)).toBe("");
  });

  it("works the value out as the module does, half up to the cent", () => {
    expect(freightValue(30_000, 18_000)).toBe(540_000);
    expect(freightValue(333, 1_500)).toBe(500);
    expect(freightValue(350, 120_500)).toBe(42_175);
    expect(freightValue(540_000, null)).toBe(540_000);
  });

  it("knows who pays from the direction and the terms", () => {
    expect(companyPaysFor("outbound", "cif")).toBe(true);
    expect(companyPaysFor("inbound", "fob")).toBe(true);
    expect(companyPaysFor("outbound", "fob")).toBe(false);
    expect(companyPaysFor("inbound", "cif")).toBe(false);
    expect(tonsOfKilograms(18_000)).toBe("18,000");
    expect(tonsOfKilograms(18_450)).toBe("18,450");
  });
});

describe("textos e caminhos", () => {
  it("names the origin of a conta in words", () => {
    expect(titleOriginLabel("input_purchase")).toBe("Compra de insumos");
    expect(titleOriginLabel("other")).toBe("other");
    expect(titleOriginLabel("broker_debit")).toBe("Débito do corretor");
    expect(generatedTitleHint("purchase")).toBe("Vem de uma compra: desfaça a compra.");
    expect(generatedTitleHint("freight")).toBe("Vem de um frete: desfaça o frete.");
    expect(originWords("sale")).toEqual({ indefinite: "uma venda", definite: "a venda" });
  });

  it("counts contas, compras and fretes", () => {
    expect(titleCountText(1)).toBe("1 conta");
    expect(titleCountText(38)).toBe("38 contas");
    expect(inputPurchaseCountText(12)).toBe("12 compras");
    expect(freightCountText(1)).toBe("1 frete");
  });

  it("builds the routes of contas and their origins", () => {
    expect(titleHref("t1", "payable")).toBe("/financeiro/contas-a-pagar/t1");
    expect(titleEditPath("t1", "receivable")).toBe("/financeiro/contas-a-receber/t1/editar");
    expect(originPath("purchase", "p1")).toBe("/comercial/compras/p1");
    expect(originPath("input_purchase", "i1")).toBe("/financeiro/compras-de-insumos/i1");
    expect(originPath("fixation", "f1")).toBeNull();
    expect(originPath("manual", null)).toBeNull();
    expect(titleOriginPath({ origin: "sale", origin_id: "s1", origin_sale_id: null })).toBe("/comercial/vendas/s1");
    expect(titleOriginPath({ origin: "sale_allocation", origin_id: "a1", origin_sale_id: "s1" })).toBe(
      "/comercial/vendas/s1",
    );
    expect(titleOriginPath({ origin: "sale_allocation", origin_id: "a1", origin_sale_id: null })).toBeNull();
    expect(titleOriginLabel("sale_allocation")).toBe("Venda");
    expect(generatedTitleHint("sale_allocation")).toBe("Vem de uma venda: desfaça a venda.");
    expect(createdByNotice("sale_allocation")).toBe(
      "Esta conta foi criada por uma venda. Para tirar, desfaça a operação.",
    );
    expect(createdByNotice("intercompany_payable")).toBe(
      "Esta conta foi criada por um acerto entre companhias. Para tirar, desfaça a operação.",
    );
    expect(createdByNotice("intercompany_refund_receivable")).toBe(
      "Esta conta foi criada por um reembolso entre companhias. Para tirar, desfaça a operação.",
    );
    expect(originTitlesPath("payable", "freight", "f1")).toBe(
      "/financeiro/contas-a-pagar?origem=freight&origem_id=f1&situacao=todas",
    );
  });

  it("works the cost of one unit out of an item's total", () => {
    expect(unitCost(1_200_000, 2_000_000, "L")).toBe(600);
    expect(unitCost(1_000, 3, "un")).toBe(333);
    expect(unitCost(1_000, 0, "kg")).toBeNull();
    expect(unitCost(null, 10, "kg")).toBeNull();
  });
});
