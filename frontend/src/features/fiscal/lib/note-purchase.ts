import type { Invoice } from "@/lib/records/invoices";

import { canHaveTicket } from "./invoice-view";
import { noteImportFields, type NotePurchase } from "./note-import-fields";

export type ReadablePurchases = Readonly<Record<NotePurchase["operation"], boolean>>;

function holdsTheNote(invoice: Invoice, purchase: NotePurchase): boolean {
  if (purchase.id !== null && purchase.id === invoice.operation_id) return true;
  return purchase.status !== "canceled" && (purchase.id === null || purchase.openedFromNote);
}

export function notePurchaseOf(invoice: Invoice): NotePurchase | null {
  const { purchase, inputPurchase } = noteImportFields(invoice);
  const held = [purchase, inputPurchase].flatMap((each) => (each && holdsTheNote(invoice, each) ? [each] : []));
  return held.find((each) => each.status !== "canceled") ?? held.at(0) ?? null;
}

export function livePurchaseOf(invoice: Invoice): NotePurchase | null {
  const purchase = notePurchaseOf(invoice);
  return purchase?.status === "canceled" ? null : purchase;
}

export function purchaseOpenedFrom(invoice: Invoice): NotePurchase | null {
  const purchase = livePurchaseOf(invoice);
  return purchase?.openedFromNote ? purchase : null;
}

export function isLinkingPurchase(invoice: Invoice): boolean {
  const purchase = livePurchaseOf(invoice);
  if (!purchase) return false;
  return invoice.operation !== purchase.operation || (purchase.id !== null && purchase.id !== invoice.operation_id);
}

export function lostItsPurchase(invoice: Invoice, readable: ReadablePurchases): boolean {
  const { purchase, inputPurchase } = noteImportFields(invoice);
  if (invoice.operation === "purchase") return !readable.purchase && purchase === null;
  return invoice.operation === "input_purchase" && !readable.input_purchase && inputPurchase === null;
}

export function canStartPurchase(invoice: Invoice, readable: ReadablePurchases): boolean {
  const { purchase, title } = noteImportFields(invoice);
  if (purchase === undefined || title !== null || !canHaveTicket(invoice)) return false;
  const current = notePurchaseOf(invoice);
  if (current) return current.status === "canceled";
  return invoice.operation_id === null || lostItsPurchase(invoice, readable);
}

export function canStartInputPurchase(invoice: Invoice & { ticket?: unknown }, readable: ReadablePurchases): boolean {
  const { inputPurchase, isEntry } = noteImportFields(invoice);
  return inputPurchase !== undefined && !isEntry && !invoice.ticket && canStartPurchase(invoice, readable);
}
