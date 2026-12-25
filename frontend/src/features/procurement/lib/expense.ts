import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { PurchaseRequest, PurchaseRequestListItem } from "../api/purchase-requests";
import { TEXT_MAX, quantityText } from "./labels";

export type ExpenseKind = "title" | "input_purchase";
export type ExpenseRights = Record<ExpenseKind, boolean>;

type Launchable = Pick<PurchaseRequest | PurchaseRequestListItem, "id" | "product_id" | "pending_expense">;

const NEW_PATHS: Record<ExpenseKind, string> = {
  title: "/financeiro/contas-a-pagar",
  input_purchase: "/financeiro/compras-de-insumos",
};

export const OTHER_KIND_LABEL: Record<ExpenseKind, string> = {
  title: "Lançar como conta a pagar",
  input_purchase: "Lançar como compra de insumos",
};

export function launchHref(kind: ExpenseKind, requestId: string): string {
  return `${NEW_PATHS[kind]}/nova?pedido=${requestId}`;
}

export function otherKind(kind: ExpenseKind): ExpenseKind {
  return kind === "title" ? "input_purchase" : "title";
}

export function suggestedKind(request: Pick<PurchaseRequest, "product_id">): ExpenseKind {
  return request.product_id === null ? "title" : "input_purchase";
}

export function launchKind(request: Launchable, rights: ExpenseRights): ExpenseKind | null {
  if (!request.pending_expense) return null;
  const suggested = suggestedKind(request);
  if (rights[suggested]) return suggested;
  return rights[otherKind(suggested)] ? otherKind(suggested) : null;
}

export function expenseState(request: Pick<PurchaseRequest, "expense">): string | null {
  const expense = request.expense;
  if (!expense) return null;
  if (!expense.recorded) return "Despesa desfeita";
  if (expense.payment === "partial") return "Pago em parte";
  return `${expense.payment === "paid" ? "Pago" : "Despesa lançada"}: ${formatMoney(expense.amount)}`;
}

export function boughtText(request: Pick<PurchaseRequest, "choice">): string | null {
  const choice = request.choice;
  if (!choice) return null;
  return choice.quote_id === null
    ? `${choice.store_name}, ${formatMoney(choice.amount)}, sem cotação`
    : `${choice.store_name}, cotação de ${formatMoney(choice.amount)}`;
}

export function expenseLink(request: Pick<PurchaseRequest, "expense">): { kind: ExpenseKind; href: string; label: string } | null {
  const expense = request.expense;
  if (!expense?.recorded) return null;
  if (expense.origin === "title") {
    return { kind: "title", href: `${NEW_PATHS.title}/${expense.origin_id}`, label: "Ver a conta a pagar" };
  }
  if (expense.origin === "input_purchase") {
    return { kind: "input_purchase", href: `${NEW_PATHS.input_purchase}/${expense.origin_id}`, label: "Ver a compra de insumos" };
  }
  return null;
}

export function chosenModel(request: PurchaseRequest): string | null {
  return request.quotes?.find((quote) => quote.id === request.choice?.quote_id)?.model ?? null;
}

export function expenseDescription(request: PurchaseRequest): string {
  const start = `Pedido ${request.number}: ${quantityText(request)} `.replaceAll("\u00a0", " ");
  const model = chosenModel(request);
  const item = [...(model ? `${request.item}, ${model}` : request.item)];
  const room = TEXT_MAX - [...start].length;
  return start + (item.length > room ? `${item.slice(0, room - 1).join("")}…` : item.join(""));
}

export function purchaseText(request: PurchaseRequest): string {
  const what = `${quantityText(request)} de ${request.item}.`;
  const date = formatCalendarDate(request.bought?.bought_on);
  const choice = request.choice;
  if (!choice) return `${what} Comprado em ${date}`;
  return `${what} Comprado: ${choice.store_name}, ${formatMoney(choice.amount)}, em ${date}`;
}

export function noticeText(request: PurchaseRequest): string {
  const bought = purchaseText(request);
  if (!request.choice) return `${bought}.`;
  return request.choice.quote_id === null ? `${bought} · sem cotação.` : `${bought}. Já preenchido com a cotação escolhida.`;
}
