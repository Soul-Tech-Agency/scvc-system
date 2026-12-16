import { describe, expect, it } from "vitest";

import { aMonthAccount, aReconciliation, aSampleLine, aSyntheticLine, aSystemRow } from "../test/factories";
import { alsoReopens, orderBlock } from "./months";
import {
  closeReason,
  memoOf,
  originLine,
  pruneSelection,
  selectionSums,
  suggestionSelection,
} from "./reconciliation";
import { DIALOG_TEXTS, MONTHS_TEXTS, RECONCILIATION_TEXTS } from "./texts";

function text(value: string): string {
  return value.replace(/ /g, " ");
}

describe("memoOf", () => {
  it("shows memo_display, or the memo without trailing spaces and hyphens", () => {
    expect(memoOf(aSampleLine())).toBe("CESTA DE RELACIONAMENTO");
    expect(memoOf(aSampleLine({ memo_display: undefined }))).toBe("CESTA DE RELACIONAMENTO");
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

  it("refuses unequal totals and an empty side", () => {
    expect(selectionSums(data, { lines: new Set([aSyntheticLine().id]), transactions: new Set(["t2"]) }).canMatch).toBe(false);
    expect(selectionSums(data, { lines: new Set([aSampleLine().id]), transactions: new Set() }).canMatch).toBe(false);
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
    expect(closeReason({ ok: false, reason: "period_not_reconciled", differences: 3, difference_cents: 0, month: null }, data)).toBe(
      "Ainda há 3 diferenças.",
    );
    expect(closeReason({ ok: false, reason: "period_not_reconciled", differences: 1, difference_cents: 0, month: null }, data)).toBe(
      "Ainda há 1 diferença.",
    );
  });

  it("names the balance difference when no line is missing", () => {
    expect(
      text(
        closeReason({ ok: false, reason: "period_not_reconciled", differences: 0, difference_cents: -120000, month: null }, data) ?? "",
      ),
    ).toBe("O saldo do sistema difere do extrato em R$ 1.200,00.");
  });

  it("maps the other refusals to their texts", () => {
    const base = { ok: false, differences: null, difference_cents: null, month: null };
    expect(closeReason({ ...base, reason: "statement_missing" }, data)).toBe("Envie o extrato para conciliar.");
    expect(closeReason({ ...base, reason: "statement_balance_missing" }, data)).toBe("Informe o saldo do extrato.");
    expect(closeReason({ ...base, reason: "period_close_order", month: "2026-06" }, data)).toBe("Feche 06/2026 desta conta antes.");
    expect(closeReason({ ...base, reason: "first_close_month_missing" }, data)).toBe("Escolha o primeiro mês a fechar desta conta.");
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
  });
});

describe("orderBlock", () => {
  it("asks for the first month, or the month to close before", () => {
    expect(orderBlock(aMonthAccount({ first_close_month: null }), "2026-07")).toEqual({ kind: "first" });
    expect(orderBlock(aMonthAccount({ last_closed_month: "2026-05" }), "2026-07")).toEqual({ kind: "order", month: "2026-06" });
    expect(orderBlock(aMonthAccount(), "2026-07")).toBeNull();
    expect(orderBlock(aMonthAccount({ first_close_month: "2026-07", last_closed_month: null }), "2026-07")).toBeNull();
  });
});

describe("alsoReopens", () => {
  it("lists the account's later months and the company's closed months", () => {
    expect(
      alsoReopens({
        accountName: "Sicredi Principal",
        month: "2026-11",
        lastClosedMonth: "2026-12",
        closedCompanyMonths: new Set(["2026-11", "2026-12"]),
        withFunrural: true,
      }),
    ).toEqual([
      "Sicredi Principal em 12/2026",
      "O mês 11/2026 (notas fiscais, Funrural, folha)",
      "O mês 12/2026",
    ]);
  });

  it("is empty when nothing else is closed", () => {
    expect(
      alsoReopens({
        accountName: "Caixa",
        month: "2026-11",
        lastClosedMonth: "2026-11",
        closedCompanyMonths: new Set(),
        withFunrural: false,
      }),
    ).toEqual([]);
  });
});

describe("texts", () => {
  it("lists what the month locks for each kind of company", () => {
    expect(DIALOG_TEXTS.lastAccount("2026-11", true, false)).toBe(
      "Esta é a última conta aberta: o mês 11/2026 também fecha e trava notas fiscais, Funrural e folha.",
    );
    expect(DIALOG_TEXTS.lastAccount("2026-11", false, false)).toBe(
      "Esta é a última conta aberta: o mês 11/2026 também fecha e trava notas fiscais e folha.",
    );
    expect(DIALOG_TEXTS.lastAccount("2026-11", true, true)).toBe(
      "Esta é a última conta aberta: o mês 11/2026 também fecha e trava notas fiscais, Funrural, folha e estoque.",
    );
    expect(DIALOG_TEXTS.closeMonthBody(false, false)).toBe(
      "O mês volta a travar notas fiscais e folha. As contas continuam fechadas.",
    );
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
