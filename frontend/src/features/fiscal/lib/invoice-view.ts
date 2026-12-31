import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { issueStatusOf, type Invoice } from "@/lib/records/invoices";

import { REMOVED_CUSTOMER_LABEL } from "./labels";

export type Counterparty = { name: string; document: string | null };

export function isIssued(invoice: Invoice): boolean {
  return invoice.direction === "issued";
}

export function isReceived(invoice: Invoice): boolean {
  return invoice.direction === "received";
}

export function canHaveTicket(invoice: Invoice): boolean {
  return isReceived(invoice) && invoice.kind !== "cte" && invoice.company_role !== "issuer";
}

export function counterpartyOf(invoice: Invoice): Counterparty {
  if (isIssued(invoice)) {
    return { name: invoice.recipient_name ?? REMOVED_CUSTOMER_LABEL, document: invoice.recipient_document };
  }
  return { name: invoice.issuer_name, document: invoice.issuer_document };
}

function hasFile(invoice: Invoice, kind: string): boolean {
  return invoice.files.some((file) => file.kind === kind);
}

export function fileOf(invoice: Invoice, kind: string) {
  return invoice.files.find((file) => file.kind === kind) ?? null;
}

export function isSettledAtSefaz(invoice: Invoice): boolean {
  const status = issueStatusOf(invoice);
  return isIssued(invoice) && (status === "authorized" || status === "canceled");
}

export function hasXml(invoice: Invoice): boolean {
  return isSettledAtSefaz(invoice) || (isReceived(invoice) && hasFile(invoice, "received_xml"));
}

export function hasDanfe(invoice: Invoice): boolean {
  return isSettledAtSefaz(invoice);
}

export function hasReceivedPdf(invoice: Invoice): boolean {
  return isReceived(invoice) && hasFile(invoice, "received_pdf");
}

export function hasReceivedXml(invoice: Invoice): boolean {
  return isReceived(invoice) && hasFile(invoice, "received_xml");
}

export function invoiceTitle(invoice: Pick<Invoice, "number">): string {
  return `Nota ${invoice.number}`;
}

export function noteSummary(invoice: Invoice): string {
  return `${invoiceTitle(invoice)} · ${formatCalendarDate(invoice.issued_on)} · ${formatMoney(invoice.total)}`;
}

export function invoiceLinkName(invoice: Pick<Invoice, "number" | "series">): string {
  return invoice.series ? `Nota ${invoice.number}, série ${invoice.series}` : `Nota ${invoice.number}`;
}

export function invoiceHref(invoice: Pick<Invoice, "id">): string {
  return `/fiscal/notas/${invoice.id}`;
}
