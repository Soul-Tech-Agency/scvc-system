import { FINANCE_PATHS, titlePath, transactionEditPath } from "@/features/finance/lib/paths";
import { monthEnd } from "@/lib/month";

import type { SystemRow } from "../api/types";

export const PERIOD_CLOSE_PATH = "/financeiro/fechamento";
export const PHONE_LIST_PARAM = "lista";

export function closeMonthPath(month: string): string {
  return `${PERIOD_CLOSE_PATH}/${month}`;
}

export function reconciliationPath(month: string, accountId: string): string {
  return `${PERIOD_CLOSE_PATH}/${month}/${encodeURIComponent(accountId)}`;
}

export function monthTransactionsPath(accountId: string, month: string): string {
  const params = new URLSearchParams({
    conta: accountId,
    periodo: "personalizado",
    de: `${month}-01`,
    ate: monthEnd(month),
  });
  return `${FINANCE_PATHS.transactions}?${params.toString()}`;
}

export function systemRowPath(row: SystemRow): string | null {
  if (row.payroll_hidden) return null;
  if (row.origin === "settlement") {
    return row.title_id ? titlePath(row.title_id, row.amount_cents < 0 ? "out" : "in") : null;
  }
  if (row.origin === "manual") return transactionEditPath(row.transaction_id);
  if (row.origin === "transfer" && row.counterpart_account_id) {
    return monthTransactionsPath(row.counterpart_account_id, row.occurred_on.slice(0, 7));
  }
  return null;
}

export function invoicePath(id: string): string {
  return `/fiscal/notas/${id}`;
}
