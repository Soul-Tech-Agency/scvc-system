import { CARD_BILL_TEXTS } from "../../lib/card-bill-texts";
import { CREDIT_RETURN, CUSTOMER_CREDIT_TEXTS } from "../../lib/customer-credit-texts";
import type { CanClose, Reconciliation, StatementLine, SystemRow } from "../api/types";
import { RECONCILIATION_TEXTS } from "./texts";
import { shortText } from "../../lib/text-limits";

export const MAX_SUGGESTIONS = 10;
export const MAX_MATCH_ITEMS = 50;
const SUGGESTED_DESCRIPTION_MAX = 200;
const CPF_OR_CNPJ =
  /(^|\D)(\d{2}\.?\d{3}\.?\d{3}\/?\d{4}-?\d{2}|[0-9A-Z]{2}\.[0-9A-Z]{3}\.[0-9A-Z]{3}\/[0-9A-Z]{4}-\d{2}|\d{3}\.?\d{3}\.?\d{3}-?\d{2})(?!\d)/gi;

export type Selection = { lines: ReadonlySet<string>; transactions: ReadonlySet<string> };

export const EMPTY_SELECTION: Selection = { lines: new Set(), transactions: new Set() };

export function memoOf(line: StatementLine): string {
  return line.memo_display;
}

export function entryDescription(line: StatementLine): string {
  return memoOf(line).replace(CPF_OR_CNPJ, "$1 ").replace(/\s+/g, " ").trim().slice(0, SUGGESTED_DESCRIPTION_MAX).trim();
}

export function byDateThenAmount<T>(dateOf: (row: T) => string, amountOf: (row: T) => number) {
  return (a: T, b: T) => dateOf(a).localeCompare(dateOf(b)) || amountOf(a) - amountOf(b);
}

export function sortedLines(lines: readonly StatementLine[]): StatementLine[] {
  return [...lines].sort(byDateThenAmount((line) => line.posted_on, (line) => line.amount_cents));
}

export function sortedRows(rows: readonly SystemRow[]): SystemRow[] {
  return [...rows].sort(byDateThenAmount((row) => row.occurred_on, (row) => row.amount_cents));
}

export function toggle(set: ReadonlySet<string>, id: string): Set<string> {
  const next = new Set(set);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

export type SelectionSums = {
  lineCount: number;
  transactionCount: number;
  statement: number;
  system: number;
  equal: boolean;
  canMatch: boolean;
  reason: string | null;
};

function matchReason(lineCount: number, transactionCount: number, statement: number, system: number): string | null {
  if (lineCount === 0 || transactionCount === 0) {
    return lineCount > 0 ? RECONCILIATION_TEXTS.pickSystem : RECONCILIATION_TEXTS.pickStatement;
  }
  if (lineCount > 1 && transactionCount > 1) return RECONCILIATION_TEXTS.manyToMany;
  if (lineCount > MAX_MATCH_ITEMS) return RECONCILIATION_TEXTS.tooMany(lineCount, "statement");
  if (transactionCount > MAX_MATCH_ITEMS) return RECONCILIATION_TEXTS.tooMany(transactionCount, "system");
  if (statement !== system) return RECONCILIATION_TEXTS.totalsDiffer(statement, system);
  return null;
}

export function selectionSums(data: Reconciliation, selection: Selection): SelectionSums {
  const lines = data.missing_in_system.filter((line) => selection.lines.has(line.id));
  const rows = data.missing_in_statement.filter((row) => selection.transactions.has(row.transaction_id));
  const statement = lines.reduce((sum, line) => sum + line.amount_cents, 0);
  const system = rows.reduce((sum, row) => sum + row.amount_cents, 0);
  const reason = matchReason(lines.length, rows.length, statement, system);
  return {
    lineCount: lines.length,
    transactionCount: rows.length,
    statement,
    system,
    equal: statement === system,
    canMatch: reason === null,
    reason,
  };
}

export function pruneSelection(data: Reconciliation, selection: Selection): Selection {
  const lineIds = new Set(data.missing_in_system.map((line) => line.id));
  const rowIds = new Set(data.missing_in_statement.map((row) => row.transaction_id));
  return {
    lines: new Set([...selection.lines].filter((id) => lineIds.has(id))),
    transactions: new Set([...selection.transactions].filter((id) => rowIds.has(id))),
  };
}

export function suggestionSelection(line: StatementLine, selection: Selection): Selection {
  const candidates = line.suggestions.slice(0, MAX_SUGGESTIONS);
  return {
    lines: new Set([...selection.lines, line.id]),
    transactions: new Set([...selection.transactions, ...candidates]),
  };
}

export function differenceCount(data: Reconciliation): number {
  return data.missing_in_system.length + data.missing_in_statement.length;
}

export function reconciliationFallback(data: Reconciliation) {
  return { differences: differenceCount(data), differenceCents: data.balances.difference_cents };
}

export function closeReason(
  canClose: CanClose,
  fallback: { differences: number; differenceCents: number | null },
): string | null {
  switch (canClose.reason) {
    case "period_not_reconciled": {
      const count = canClose.differences ?? fallback.differences;
      if (count > 0) return RECONCILIATION_TEXTS.differences(count);
      const cents = canClose.difference_cents ?? fallback.differenceCents ?? 0;
      return RECONCILIATION_TEXTS.balanceDiffers(Math.abs(cents));
    }
    case "statement_missing":
      return RECONCILIATION_TEXTS.sendToReconcile;
    case "statement_balance_missing":
      return RECONCILIATION_TEXTS.typeBalance;
    case "period_close_order":
      return canClose.month ? RECONCILIATION_TEXTS.closeOrder(canClose.month) : RECONCILIATION_TEXTS.beforeFirstMonth;
    case "first_close_month_missing":
      return RECONCILIATION_TEXTS.firstMonth;
    default:
      return null;
  }
}

export function counterpartName(row: SystemRow): string {
  return row.counterpart_account_name ?? RECONCILIATION_TEXTS.removedAccount;
}

export function originLine(row: SystemRow): string {
  switch (row.origin) {
    case "settlement":
      return row.amount_cents < 0 ? RECONCILIATION_TEXTS.payableSettlement : RECONCILIATION_TEXTS.receivableSettlement;
    case "transfer":
      return row.amount_cents < 0
        ? RECONCILIATION_TEXTS.transferTo(counterpartName(row))
        : RECONCILIATION_TEXTS.transferFrom(counterpartName(row));
    case "intercompany":
      return RECONCILIATION_TEXTS.intercompany;
    case "card_bill":
      return CARD_BILL_TEXTS.payment;
    case "card_refund":
      return CARD_BILL_TEXTS.refund;
    case CREDIT_RETURN:
      return CUSTOMER_CREDIT_TEXTS.returned;
    default:
      return RECONCILIATION_TEXTS.manualOrigin(row.category_name);
  }
}

export function rowTitle(row: SystemRow): string {
  return row.partner_name ?? row.counterpart_account_name ?? shortText(row.description);
}

export function matchIds(data: Reconciliation | undefined): string[] {
  return data ? data.matched.map((match) => match.match_id) : [];
}
