import { FINANCE_PATHS, titlePath, transactionEditPath } from "@/features/finance/lib/paths";
import { monthEnd } from "@/lib/month";

import type { SystemRow } from "../api/types";

export const PERIOD_CLOSE_PATH = "/financeiro/fechamento";
export const PHONE_LIST_PARAM = "lista";

export function closeMonthPath(month: string): string {
  return `${PERIOD_CLOSE_PATH}/${month}`;
}

export function reconciliationPath(month: string, accountId: string): string {
  return `${PERIOD_CLOSE_PATH}/${month}/${accountId}`;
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

export function systemRowPath(row: SystemRow): string {
  if (row.origin === "settlement" && row.title_id) {
    return titlePath(row.title_id, row.amount_cents < 0 ? "out" : "in");
  }
  return transactionEditPath(row.transaction_id);
}

export function invoicePath(id: string): string {
  return `/fiscal/notas/${id}`;
}
