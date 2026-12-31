import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { ApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { fileNameFromDisposition } from "@/lib/files";
import { FINANCE_SCOPE } from "@/lib/records/finance-keys";
import {
  fetchInvoices,
  fetchIssueRecipients,
  invoiceKeys,
  issueStatusOf,
  type DownloadedFile,
  type Invoice,
  type InvoiceIssueStatus,
  type InvoiceListParams,
} from "@/lib/records/invoices";
import { ANOTHER_MODULE_WINDOW, useWaitWindow } from "@/lib/wait-window";

import { importKeys } from "../import/import-queries";
import { isLinkingPurchase } from "../lib/note-purchase";
import { isNotFound } from "../lib/page-errors";

export const ATTACH_INVOICE_PATH = "/invoices";
const NOTE_GONE = "Esta nota não existe mais.";

export type UpdateInvoiceBody = components["schemas"]["UpdateInvoiceBody"];
export type CorrectInvoiceBody = components["schemas"]["CorrectInvoiceBody"];
export type AttachInvoiceForm = components["schemas"]["AttachInvoiceForm"];
export type AttachedInvoice = components["schemas"]["AttachInvoiceBody"]["data"];
export type DetailedInvoice = components["schemas"]["InvoiceDetailData"];

export type AttachInvoiceParts = {
  xml: File | null;
  pdf: File | null;
  fields: Record<string, string>;
};

export function attentionParams(status: InvoiceIssueStatus): InvoiceListParams {
  return { direction: "issued", status, per_page: 1 };
}

export async function fetchInvoice(id: string, signal?: AbortSignal): Promise<DetailedInvoice> {
  return dataOf(await api.GET("/invoices/{id}", { params: { path: { id } }, signal })).data;
}

export async function retryInvoice(id: string, secondNote: boolean): Promise<Invoice> {
  const body = secondNote ? { confirm_second_note: true } : undefined;
  return dataOf(await api.POST("/invoices/{id}/retry", { params: { path: { id } }, body })).data;
}

export function useRetryRecipient(
  invoice:
    | Pick<Invoice, "id" | "issue" | "operation_id" | "recipient_document" | "recipient_unit_name">
    | undefined,
) {
  const canCreate = useCan("invoice:create");
  const toBranch = invoice?.recipient_unit_name && issueStatusOf(invoice) === "rejected";
  const { data, isError } = useQuery({
    queryKey: [...invoiceKeys.detail(invoice?.id ?? ""), "retry-recipient"],
    queryFn: async ({ signal }) => {
      if (!invoice?.operation_id) return null;
      const documents = await fetchIssueRecipients(invoice.operation_id, signal);
      if (documents.every(({ document }) => document === invoice.recipient_document)) return null;
      const path = { id: invoice.id };
      return dataOf(await api.POST("/invoices/{id}/retry/preview", { params: { path }, signal })).data
        .recipient_document;
    },
    enabled: canCreate && Boolean(toBranch),
    staleTime: 0,
    retry: false,
  });
  return isError ? null : data;
}

export async function cancelInvoice(id: string, reason: string): Promise<Invoice> {
  return dataOf(
    await api.POST("/invoices/{id}/cancel", { params: { path: { id } }, body: { reason } }),
  ).data;
}

export async function correctInvoice(id: string, body: CorrectInvoiceBody) {
  return dataOf(await api.POST("/invoices/{id}/corrections", { params: { path: { id } }, body })).data;
}

export async function downloadCorrectionFile(
  invoice: Pick<Invoice, "id" | "access_key">,
  sequence: number,
): Promise<DownloadedFile> {
  const result = await api.GET("/invoices/{id}/corrections/{sequence}/xml", {
    params: { path: { id: invoice.id, sequence } },
    parseAs: "blob",
  });
  return {
    blob: dataOf(result),
    fileName:
      fileNameFromDisposition(result.response.headers.get("Content-Disposition")) ??
      `${invoice.access_key ?? invoice.id}-cce-${sequence}.xml`,
  };
}

export async function removeInvoice(id: string): Promise<Invoice> {
  return dataOf(await api.DELETE("/invoices/{id}", { params: { path: { id } } })).data;
}

export async function updateInvoice(id: string, body: UpdateInvoiceBody): Promise<Invoice> {
  return dataOf(await api.PATCH("/invoices/{id}", { params: { path: { id } }, body })).data;
}

export function attachFormData({ xml, pdf, fields }: AttachInvoiceParts): FormData {
  const form = new FormData();
  if (xml) form.append("xml", xml, xml.name);
  if (pdf) form.append("pdf", pdf, pdf.name);
  for (const [name, value] of Object.entries(fields)) {
    if (value !== "") form.append(name, value);
  }
  return form;
}

export async function attachInvoice(
  parts: AttachInvoiceParts,
  key: string,
  companyId?: string,
): Promise<{ invoice: AttachedInvoice; alreadySaved: boolean; restored: boolean; ignored: string[] }> {
  const form = attachFormData(parts);
  const body: AttachInvoiceForm = {};
  const result = await api.POST(ATTACH_INVOICE_PATH, {
    body,
    bodySerializer: () => form,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  const { data, restored, ignored } = dataOf(result);
  return { invoice: data, alreadySaved: result.response.status === 200 && !restored, restored, ignored };
}

export function invoiceQueryOptions(id: string) {
  return queryOptions({
    queryKey: invoiceKeys.detail(id),
    queryFn: ({ signal }) => fetchInvoice(id, signal),
  });
}

export async function readNoteAgain(queryClient: QueryClient, id: string): Promise<void> {
  try {
    await queryClient.fetchQuery({ ...invoiceQueryOptions(id), staleTime: 0 });
  } catch (error) {
    throw isNotFound(error) ? new ApiError({ status: 404, code: "not_found", message: NOTE_GONE }) : error;
  }
}

export function useInvoices(params: InvoiceListParams) {
  return useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useAttentionCount(status: InvoiceIssueStatus) {
  const params = attentionParams(status);
  return useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    select: (page) => page.meta.total,
  });
}

export function usePurchaseNotes(purchaseId: string | null, { enabled = true } = {}) {
  const canRead = useCan("invoice:read");
  const params: InvoiceListParams = {
    operation: "purchase",
    operation_id: purchaseId ?? "",
    direction: "received",
    per_page: 100,
  };
  return useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    enabled: enabled && canRead && purchaseId !== null,
  });
}

export function useInvoice(id: string) {
  const wait = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const query = useQuery({
    ...invoiceQueryOptions(id),
    refetchInterval: wait.refetchWhile(
      (invoice: Invoice) => issueStatusOf(invoice) === "processing" || isLinkingPurchase(invoice),
    ),
    refetchIntervalInBackground: false,
  });
  return { query, timedOut: wait.timedOut, restartWait: wait.restart };
}

function refreshNotes(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: [FINANCE_SCOPE] });
  return queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() });
}

function useInvoiceMutation<TVariables>(mutationFn: (variables: TVariables) => Promise<Invoice>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: (invoice) => {
      const queryKey = invoiceKeys.detail(invoice.id);
      queryClient.setQueryData<Invoice>(queryKey, (read) => ({ ...read, ...invoice }));
      void queryClient.invalidateQueries({ queryKey, refetchType: "none" });
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: importKeys.all });
      return refreshNotes(queryClient);
    },
  });
}

export function useRetryInvoice(id: string) {
  return useInvoiceMutation((secondNote: boolean) => retryInvoice(id, secondNote));
}

export function useCancelInvoice(id: string) {
  return useInvoiceMutation((reason: string) => cancelInvoice(id, reason));
}

export function useCorrectInvoice(id: string) {
  return useMutation({ mutationFn: (body: CorrectInvoiceBody) => correctInvoice(id, body) });
}

export function useUpdateInvoice(id: string) {
  return useInvoiceMutation((body: UpdateInvoiceBody) => updateInvoice(id, body));
}

export function useLinkInvoice(id: string) {
  const queryClient = useQueryClient();
  return useInvoiceMutation(async (link: Pick<UpdateInvoiceBody, "operation" | "operation_id">) => {
    try {
      return await updateInvoice(id, { ...link, expected_operation_id: null });
    } catch (error) {
      if (isNotFound(error)) await readNoteAgain(queryClient, id);
      throw error;
    }
  });
}

export function useAttachInvoice() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(ATTACH_INVOICE_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...parts }: AttachInvoiceParts & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await attachInvoice(parts, key, companyId), answerLost)),
    onSuccess: ({ invoice }) => {
      queryClient.removeQueries({ queryKey: invoiceKeys.detail(invoice.id) });
    },
    onSettled: () => refreshNotes(queryClient),
  });
}

export function useRemoveInvoice() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeInvoice,
    onSuccess: (invoice) => {
      queryClient.removeQueries({ queryKey: invoiceKeys.detail(invoice.id) });
    },
    onSettled: () => refreshNotes(queryClient),
  });
}
