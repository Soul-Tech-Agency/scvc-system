import type { Invoice } from "@/lib/records/invoices";

import { canHaveTicket } from "./invoice-view";
import { noteImportFields, type NotePurchase } from "./note-import-fields";

export function notePurchaseOf(invoice: Invoice): NotePurchase | null {
  const { purchase } = noteImportFields(invoice);
  if (!purchase) return null;
  if (purchase.id !== null && purchase.id === invoice.operation_id) return purchase;
  const holdsTheNote = purchase.status !== "canceled" && (purchase.id === null || purchase.openedFromNote);
  return holdsTheNote ? purchase : null;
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
  return invoice.operation !== "purchase" || (purchase.id !== null && purchase.id !== invoice.operation_id);
}

export function lostItsPurchase(invoice: Invoice, canReadPurchases: boolean): boolean {
  return !canReadPurchases && invoice.operation === "purchase" && noteImportFields(invoice).purchase === null;
}

export function canStartPurchase(invoice: Invoice, canReadPurchases: boolean): boolean {
  const { purchase, title } = noteImportFields(invoice);
  if (purchase === undefined || title !== null || !canHaveTicket(invoice)) return false;
  const current = notePurchaseOf(invoice);
  if (current) return current.status === "canceled";
  return invoice.operation_id === null || lostItsPurchase(invoice, canReadPurchases);
}
