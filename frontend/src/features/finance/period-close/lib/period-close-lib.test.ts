import { describe, expect, it } from "vitest";

import { aReconciliation, aSampleLine, aSyntheticLine, aSystemRow } from "../test/factories";
import { alsoReopens } from "./months";
import { reconciliationPath, systemRowPath } from "./paths";
import {
  closeReason,
  entryDescription,
  memoOf,
  reconciliationFallback,
  originLine,
  pruneSelection,
  selectionSums,
  suggestionSelection,
} from "./reconciliation";
import { DIALOG_TEXTS, MONTH_TEXTS, MONTHS_TEXTS, RECONCILIATION_TEXTS, lockLines } from "./texts";

function text(value: string): string {
  return value.replace(/ /g, " ");
}

describe("systemRowPath", () => {
  it("opens a manual transaction's edit page", () => {
    expect(systemRowPath(aSystemRow({ transaction_id: "tx-1" }))).toBe("/financeiro/lancamentos/tx-1/editar");
  });

  it("opens the settled title, never an edit form", () => {
    expect(systemRowPath(aSystemRow({ origin: "settlement", title_id: "t-1", amount_cents: -100 }))).toBe("/financeiro/contas-a-pagar/t-1");
    expect(systemRowPath(aSystemRow({ origin: "settlement", title_id: "t-2", amount_cents: 100 }))).toBe("/financeiro/contas-a-receber/t-2");
    expect(systemRowPath(aSystemRow({ origin: "settlement", title_id: null }))).toBeNull();
  });

  it("opens the other account's statement of the same month for a transfer (R7.1)", () => {
    expect(systemRowPath(aSystemRow({ origin: "transfer", counterpart_account_id: "acc-2", occurred_on: "2026-07-20" }))).toBe(
      "/financeiro/lancamentos?conta=acc-2&periodo=personalizado&de=2026-07-01&ate=2026-07-31",
    );
    expect(systemRowPath(aSystemRow({ origin: "transfer", counterpart_account_id: null }))).toBeNull();
  });

  it("has no link for intercompany rows", () => {
    expect(systemRowPath(aSystemRow({ origin: "intercompany" }))).toBeNull();
  });

  it("has no link for a payroll row the member may not see (#158)", () => {
    expect(systemRowPath(aSystemRow({ payroll_hidden: true }))).toBeNull();
  });
});

describe("memoOf", () => {
  it("shows the API's memo_display", () => {
    expect(memoOf(aSampleLine())).toBe("CESTA DE RELACIONAMENTO");
  });
});

describe("entryDescription", () => {
  it.each([
    ["TARIFA PACOTE", "TARIFA PACOTE"],
    ["PIX ENVIADO 123.456.789-09 JOSE", "PIX ENVIADO JOSE"],
    ["PIX ENVIADO 12345678909", "PIX ENVIADO"],
    ["TED 12.345.678/0001-95 CEREAIS EXEMPLO", "TED CEREAIS EXEMPLO"],
    ["12345678000195 CEREAIS EXEMPLO", "CEREAIS EXEMPLO"],
    ["PIX CEREAIS EXEMPLO 12.ABC.345/01DE-35", "PIX CEREAIS EXEMPLO"],
    ["Pix para cnpj ab.cde.345/01fg-35 em 12/11", "Pix para cnpj em 12/11"],
    ["PIX 12/11-123.456.789-09 JOSE", "PIX 12/11- JOSE"],
    ["123.456.789-09 987.654.321-00", ""],
    ["TARIFA 11/2026 DOC 123456789", "TARIFA 11/2026 DOC 123456789"],
    ["BOLETO 1234567890123", "BOLETO 1234567890123"],
  ])("takes the CPF and the CNPJ out of the bank's text: %s", (memo, description) => {
    expect(entryDescription(aSampleLine({ memo_display: memo }))).toBe(description);
  });

  it("stops at the 200 letters an entry takes", () => {
    expect(entryDescription(aSampleLine({ memo_display: "A".repeat(250) }))).toHaveLength(200);
  });
});

describe("selectionSums", () => {
  const data = aReconciliation({
    missing_in_system: [aSampleLine(), aSyntheticLine()],
    missing_in_statement: [
      aSystemRow(),
      aSystemRow({ transaction_id: "t2", amount_cents: 100000 }),
      aSystemRow({ transaction_id: "t3", amount_cents: 20000 }),
    ],
  });

  it("matches one line to several transactions with equal signed totals", () => {
    const sums = selectionSums(data, {
      lines: new Set([aSyntheticLine().id]),
      transactions: new Set(["t2", "t3"]),
    });
    expect(sums).toMatchObject({ statement: 120000, system: 120000, equal: true, canMatch: true });
  });

  it("gives the first reason that applies, in the spec's order (M4)", () => {
    const reasonOf = (lines: string[], transactions: string[]) =>
      text(selectionSums(data, { lines: new Set(lines), transactions: new Set(transactions) }).reason ?? "");
    expect(reasonOf([aSampleLine().id], [])).toBe("Escolha também um lançamento do sistema.");
    expect(reasonOf([], ["t2"])).toBe("Escolha também uma linha do extrato.");
    expect(reasonOf([aSampleLine().id, aSyntheticLine().id], ["t2", "t3"])).toBe(
      "Escolha uma linha de um lado e uma ou mais do outro. Não dá para conciliar várias com várias.",
    );
    expect(reasonOf([aSyntheticLine().id], ["t2"])).toBe("Os valores não batem: extrato R$ 1.200,00, sistema R$ 1.000,00.");
    expect(reasonOf([aSyntheticLine().id], ["t2", "t3"])).toBe("");
  });

  it("refuses more than 50 on a side", () => {
    const many = Array.from({ length: 51 }, (_, index) => aSystemRow({ transaction_id: `m${index}`, amount_cents: 1 }));
    const big = aReconciliation({ missing_in_system: [aSyntheticLine({ amount_cents: 51 })], missing_in_statement: many });
    const sums = selectionSums(big, { lines: new Set([aSyntheticLine().id]), transactions: new Set(many.map((row) => row.transaction_id)) });
    expect(sums.reason).toBe("Dá para conciliar até 50 de cada vez. Você escolheu 51 no sistema.");
    expect(sums.canMatch).toBe(false);
  });

  it("drops ids that left the lists", () => {
    const pruned = pruneSelection(aReconciliation({ missing_in_system: [], missing_in_statement: [] }), {
      lines: new Set([aSampleLine().id]),
      transactions: new Set(["t2"]),
    });
    expect(pruned.lines.size + pruned.transactions.size).toBe(0);
  });

  it("selects at most 10 suggestions", () => {
    const ids = Array.from({ length: 12 }, (_, index) => `s${index}`);
    const next = suggestionSelection(aSyntheticLine({ suggestions: ids, suggestions_truncated: true }), {
      lines: new Set(),
      transactions: new Set(),
    });
    expect(next.transactions.size).toBe(10);
    expect(next.lines.has(aSyntheticLine().id)).toBe(true);
  });
});

describe("closeReason", () => {
  const data = aReconciliation();

  it("says how many differences remain, in the singular too", () => {
    expect(closeReason({ ok: false, reason: "period_not_reconciled", differences: 3, difference_cents: 0, month: null }, reconciliationFallback(data))).toBe(
      "Ainda há 3 diferenças.",
    );
    expect(closeReason({ ok: false, reason: "period_not_reconciled", differences: 1, difference_cents: 0, month: null }, reconciliationFallback(data))).toBe(
      "Ainda há 1 diferença.",
    );
  });

  it("names the balance difference when no line is missing", () => {
    expect(
      text(
        closeReason({ ok: false, reason: "period_not_reconciled", differences: 0, difference_cents: -120000, month: null }, reconciliationFallback(data)) ?? "",
      ),
    ).toBe("O saldo do sistema difere do extrato em R$ 1.200,00.");
  });

  it("maps the other refusals to their texts", () => {
    const base = { ok: false, differences: null, difference_cents: null, month: null };
    expect(closeReason({ ...base, reason: "statement_missing" }, reconciliationFallback(data))).toBe("Envie o extrato para conciliar.");
    expect(closeReason({ ...base, reason: "statement_balance_missing" }, reconciliationFallback(data))).toBe("Informe o saldo do extrato.");
    expect(closeReason({ ...base, reason: "period_close_order", month: "2026-06" }, reconciliationFallback(data))).toBe("Feche 06/2026 desta conta antes.");
    expect(closeReason({ ...base, reason: "period_close_order", month: null }, reconciliationFallback(data))).toBe(
      "Esta conta só fecha a partir do primeiro mês escolhido nas configurações.",
    );
    expect(closeReason({ ...base, reason: "first_close_month_missing" }, reconciliationFallback(data))).toBe("Escolha o primeiro mês a fechar desta conta.");
  });
});

describe("originLine", () => {
  it("names each origin as the transactions list does", () => {
    expect(originLine(aSystemRow())).toBe("Manual · Tarifas");
    expect(originLine(aSystemRow({ origin: "settlement" }))).toBe("Baixa de conta a pagar");
    expect(originLine(aSystemRow({ origin: "settlement", amount_cents: 100 }))).toBe("Baixa de conta a receber");
    expect(originLine(aSystemRow({ origin: "transfer", counterpart_account_name: "Caixa da balança" }))).toBe(
      "Transferência para Caixa da balança",
    );
    expect(originLine(aSystemRow({ origin: "intercompany" }))).toBe("Pagamento entre companhias");
    expect(originLine(aSystemRow({ origin: "card_bill" }))).toBe("Pagamento de fatura");
    expect(originLine(aSystemRow({ origin: "card_refund" }))).toBe("Reembolso no cartão");
    expect(originLine(aSystemRow({ origin: "credit_return" }))).toBe("Devolução a cliente");
  });
});

describe("alsoReopens", () => {
  it("lists the account's later months and the company's closed months", () => {
    expect(
      alsoReopens({
        accountName: "Sicredi Principal",
        month: "2026-11",
        preview: { account_months: ["2026-11", "2026-12"], company_months: ["2026-11", "2026-12"] },
        stockLocked: true,
      }),
    ).toEqual([
      "Sicredi Principal em 12/2026",
      "O mês 11/2026 (notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque)",
      "O mês 12/2026 (notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque)",
    ]);
  });

  it("is empty when nothing else is closed", () => {
    expect(
      alsoReopens({
        accountName: "Caixa",
        month: "2026-11",
        preview: { account_months: ["2026-11"], company_months: [] },
        stockLocked: true,
      }),
    ).toEqual([]);
  });
});

describe("texts", () => {
  it("reads one suggestion in the singular (R7.4)", () => {
    expect(RECONCILIATION_TEXTS.suggestions(1)).toBe("Sugestão: 1 lançamento");
    expect(RECONCILIATION_TEXTS.suggestions(3)).toBe("Sugestão: 3 lançamentos");
  });

  it("lists what a reopened month frees (T-73, T-112)", () => {
    expect(DIALOG_TEXTS.alsoMonth("2026-11", DIALOG_TEXTS.alsoMonthDetail(false))).toBe("O mês 11/2026 (notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários)");
    expect(DIALOG_TEXTS.reopenMonthBody(false)).toBe(
      "Só o mês reabre: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários deste mês voltam a aceitar alterações. As contas continuam fechadas.",
    );
    expect(DIALOG_TEXTS.reopenMonthBody(true)).toBe(
      "Só o mês reabre: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque deste mês voltam a aceitar alterações. As contas continuam fechadas.",
    );
    expect(MONTH_TEXTS.reopened(false)).toBe("Este mês está reaberto: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários voltam a aceitar alterações.");
  });

  it("lists only what the month locks today", () => {
    expect(DIALOG_TEXTS.lastAccount("2026-11", false)).toBe(
      "Esta é a última conta aberta: o mês 11/2026 também fecha e trava notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários. Lance antes as contas e os salários que faltam.",
    );
    expect(DIALOG_TEXTS.lastAccount("2026-11", true)).toBe(
      "Esta é a última conta aberta: o mês 11/2026 também fecha e trava notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque. Lance antes as contas e os salários que faltam.",
    );
    expect(DIALOG_TEXTS.closeMonthBody(false)).toBe("O mês volta a travar notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários. As contas continuam fechadas.");
    expect(DIALOG_TEXTS.closeMonthBody(true)).toBe("O mês volta a travar notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque. As contas continuam fechadas.");
  });

  it("says that only the stock may still be out of the lock", () => {
    const unlocked = (stockLocked: boolean) => lockLines(stockLocked).filter((line) => line.closed === null).map((line) => line.key);
    expect(unlocked(false)).toEqual(["stock"]);
    expect(unlocked(true)).toEqual([]);
  });

  it("has a singular for every count", () => {
    expect(RECONCILIATION_TEXTS.readCounts(1, 0)).toBe("1 lançamento lido · 0 conciliados sozinhos");
    expect(RECONCILIATION_TEXTS.readCounts(1, 1)).toBe("1 lançamento lido · 1 conciliado sozinho");
    expect(RECONCILIATION_TEXTS.statementLine("03/12/2026", "Ana", 1)).toBe("Extrato enviado em 03/12/2026 por Ana · 1 lançamento");
    expect(RECONCILIATION_TEXTS.duplicates(1)).toBe("1 lançamento repetido no arquivo foi ignorado.");
    expect(DIALOG_TEXTS.droppedCount(1)).toBe("1 conciliação feita à mão foi desfeita.");
    expect(text(RECONCILIATION_TEXTS.matchedStatus(1, 2, 0))).toBe(
      "Conciliado: 1 linha do extrato com 2 lançamentos. Diferença R$ 0,00.",
    );
    expect(MONTHS_TEXTS.count(1)).toBe("1 mês.");
    expect(DIALOG_TEXTS.countsToast(false, 1, 1)).toBe("Extrato enviado. 1 lançamento lido, 1 conciliado sozinho.");
  });
});

describe("reconciliationPath", () => {
  it("encodes the account id", () => {
    expect(reconciliationPath("2026-07", "0a000000-0000-4000-8000-000000000002")).toBe(
      "/financeiro/fechamento/2026-07/0a000000-0000-4000-8000-000000000002",
    );
    expect(reconciliationPath("2026-07", "../x?y")).toBe("/financeiro/fechamento/2026-07/..%2Fx%3Fy");
  });
});
