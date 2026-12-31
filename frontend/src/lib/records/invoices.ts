import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { fileNameFromDisposition } from "@/lib/files";

export type Invoice = components["schemas"]["InvoiceData"];
export type InvoicePage = components["schemas"]["InvoiceListBody"];
export type InvoiceListParams = NonNullable<operations["fiscal_invoice_list"]["parameters"]["query"]>;
export type IssueInvoiceBody = components["schemas"]["IssueInvoiceBody"];
export type InvoicePreview = components["schemas"]["InvoicePreviewData"];
export type IssueRecipient = components["schemas"]["IssueRecipientData"];
export type InvoicePreviewVehicle = components["schemas"]["InvoicePreviewVehicle"];

export type InvoiceIssueStatus = "processing" | "authorized" | "rejected" | "denied" | "canceled" | "voided";
export type InvoiceOperation = "sale" | "purchase" | "input_purchase" | "freight";
export type InvoiceFileKind = "xml" | "pdf";

export const INVOICE_STATUSES: readonly InvoiceIssueStatus[] = [
  "processing",
  "authorized",
  "rejected",
  "denied",
  "canceled",
  "voided",
];

export const invoiceKeys = {
  all: ["invoices"] as const,
  lists: () => [...invoiceKeys.all, "list"] as const,
  list: (params: InvoiceListParams) => [...invoiceKeys.lists(), params] as const,
  details: () => [...invoiceKeys.all, "detail"] as const,
  detail: (id: string) => [...invoiceKeys.details(), id] as const,
};

export function issueStatusOf(invoice: Pick<Invoice, "issue">): InvoiceIssueStatus | null {
  const status = invoice.issue?.status;
  return INVOICE_STATUSES.find((value) => value === status) ?? null;
}

export function isHomologation(invoice: Pick<Invoice, "issue">): boolean {
  return invoice.issue?.environment === "homologation";
}

export async function fetchInvoices(
  params: InvoiceListParams,
  signal?: AbortSignal,
): Promise<InvoicePage> {
  return dataOf(await api.GET("/invoices", { params: { query: params }, signal }));
}

export async function issueInvoice(body: IssueInvoiceBody): Promise<Invoice> {
  return dataOf(await api.POST("/invoices/issue", { body })).data;
}

export function issuePreviewKey(saleId: string, secondNote: boolean, recipientId: string) {
  return ["invoice-issue-preview", saleId, secondNote, recipientId] as const;
}

export async function previewIssue(
  saleId: string,
  secondNote: boolean,
  recipientId: string,
  signal?: AbortSignal,
): Promise<InvoicePreview> {
  const body = {
    sale_id: saleId,
    ...(recipientId ? { recipient_document_id: recipientId } : {}),
    ...(secondNote ? { confirm_second_note: true } : {}),
  };
  return dataOf(await api.POST("/invoices/issue/preview", { body, signal })).data;
}

export function issueRecipientsKey(saleId: string) {
  return ["invoice-issue-recipients", saleId] as const;
}

export async function fetchIssueRecipients(saleId: string, signal?: AbortSignal): Promise<IssueRecipient[]> {
  return dataOf(await api.GET("/invoices/issue/recipients", { params: { query: { sale_id: saleId } }, signal })).data
    .documents;
}

export type DownloadedFile = { blob: Blob; fileName: string };

export async function downloadInvoiceFile(
  invoice: Pick<Invoice, "id" | "access_key">,
  kind: InvoiceFileKind,
): Promise<DownloadedFile> {
  const options = { params: { path: { id: invoice.id } }, parseAs: "blob" as const };
  const result =
    kind === "xml"
      ? await api.GET("/invoices/{id}/xml", options)
      : await api.GET("/invoices/{id}/pdf", options);
  const blob = dataOf(result);
  const fallback = `nota-${invoice.access_key ?? invoice.id}.${kind}`;
  return {
    blob,
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")) ?? fallback,
  };
}

export const SALE_CHANGED_CODE = "sale_changed";

export function isUnsentAfterSaleChange(invoice: Pick<Invoice, "issue">): boolean {
  return issueStatusOf(invoice) === "rejected" && invoice.issue?.answers.at(-1)?.code === SALE_CHANGED_CODE;
}

export function unsentNoteText(number: string): string {
  return `A venda mudou antes do envio, e a nota ${number} não foi enviada à SEFAZ. Confira a venda e envie a nota de novo: o número continua reservado para ela.`;
}
