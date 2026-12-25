import type { ReactNode } from "react";

export type ExpensePreset = {
  requestId: string;
  requestHref: string;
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

export function supplierHint(storeName: string): string {
  return `Na compra, a loja foi “${storeName}”. Procure o fornecedor com esse nome ou cadastre um novo.`;
}

export function launchedHref(preset: ExpensePreset): string {
  return `${preset.requestHref}?despesa=lancada`;
}
