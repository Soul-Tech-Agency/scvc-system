import type { ReactNode } from "react";

import { isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";

export type ExpensePreset = {
  requestId: string;
  requestHref: string;
  version: number | null;
  reread: () => Promise<unknown>;
  notice: ReactNode;
  description: string;
  storeName: string | null;
  amount: number | null;
  boughtOn: string;
  productId: string | null;
  quantity: string;
  unit: string;
  quantityText: string;
  change?: ExpenseChange | null;
  approvalFrom?: number | null;
};

export type ExpenseChange = {
  text: string;
  preset: ExpensePreset;
  kept: boolean;
  take: () => void;
  keep: () => void;
};

export const SEE_REQUEST = "Ver o pedido";

export const REQUEST_REFUSALS: ReadonlySet<string> = new Set(["purchase_request_not_bought", "purchase_request_has_expense"]);

export async function rereadIfChanged(error: unknown, preset: ExpensePreset | null): Promise<void> {
  if (isApiError(error) && error.code === "purchase_request_changed") await preset?.reread();
}

export function supplierHint(storeName: string): string {
  return `Na compra, a loja foi “${storeName}”. Procure o fornecedor com esse nome ou cadastre um novo.`;
}

export function launchedHref(preset: ExpensePreset): string {
  return `${preset.requestHref}?despesa=lancada`;
}

export function overApprovalText(total: number | null, approvalFrom: number | null | undefined): string | null {
  return total !== null && typeof approvalFrom === "number" && total >= approvalFrom
    ? `Comprado sem aprovação: a despesa de ${formatMoney(total)} chega ao valor que pede aprovação (a partir de ${formatMoney(approvalFrom)}).`
    : null;
}
