import type { components } from "@/lib/api/schema";
import type { Invoice } from "@/lib/records/invoices";

export type InvoiceCorrection = components["schemas"]["InvoiceCorrectionItemData"];

export function correctionsOf(
  invoice: Invoice & { corrections?: readonly InvoiceCorrection[] },
): readonly InvoiceCorrection[] {
  return invoice.corrections ?? [];
}

export function correctionInForce(corrections: readonly InvoiceCorrection[]): InvoiceCorrection | null {
  return corrections.find((letter) => letter.in_force) ?? null;
}

const DUPLICATE_EVENT = "573";

export function nextSequence(corrections: readonly InvoiceCorrection[]): number {
  const taken = corrections.filter((letter) => letter.status !== "rejected" || letter.code === DUPLICATE_EVENT);
  return Math.max(0, ...taken.map((letter) => letter.sequence)) + 1;
}
