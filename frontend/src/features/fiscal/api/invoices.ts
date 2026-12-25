import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { singleUpload } from "@/lib/api/upload";
import type { components } from "@/lib/api/schema";
import {
  fetchInvoices,
  invoiceKeys,
  issueStatusOf,
  type Invoice,
  type InvoiceIssueStatus,
  type InvoiceListParams,
} from "@/lib/records/invoices";
import { ANOTHER_MODULE_WINDOW, useWaitWindow } from "@/lib/wait-window";

export type UpdateInvoiceBody = components["schemas"]["UpdateInvoiceBody"];
export type AttachInvoiceForm = components["schemas"]["AttachInvoiceForm"];

export type AttachInvoiceParts = {
  xml: File | null;
  pdf: File | null;
  fields: Record<string, string>;
};

export function attentionParams(status: InvoiceIssueStatus): InvoiceListParams {
  return { direction: "issued", status, per_page: 1 };
}

export async function fetchInvoice(id: string, signal?: AbortSignal): Promise<Invoice> {
  return dataOf(await api.GET("/invoices/{id}", { params: { path: { id } }, signal })).data;
}

export async function retryInvoice(id: string): Promise<Invoice> {
  return dataOf(await api.POST("/invoices/{id}/retry", { params: { path: { id } } })).data;
}

export async function cancelInvoice(id: string, reason: string): Promise<Invoice> {
  return dataOf(
    await api.POST("/invoices/{id}/cancel", { params: { path: { id } }, body: { reason } }),
  ).data;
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

export async function attachInvoice(parts: AttachInvoiceParts): Promise<Invoice> {
  const form = attachFormData(parts);
  const body: AttachInvoiceForm = {};
  return dataOf(await singleUpload(api.POST("/invoices", { body, bodySerializer: () => form }))).data;
}

export function invoiceQueryOptions(id: string) {
  return queryOptions({
    queryKey: invoiceKeys.detail(id),
    queryFn: ({ signal }) => fetchInvoice(id, signal),
  });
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

export function useInvoice(id: string) {
  const wait = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const query = useQuery({
    ...invoiceQueryOptions(id),
    refetchInterval: wait.refetchWhile((invoice: Invoice) => issueStatusOf(invoice) === "processing"),
    refetchIntervalInBackground: false,
  });
  return { query, timedOut: wait.timedOut, restartWait: wait.restart };
}

function useInvoiceMutation<TVariables>(mutationFn: (variables: TVariables) => Promise<Invoice>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: (invoice) => {
      queryClient.setQueryData(invoiceKeys.detail(invoice.id), invoice);
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() }),
  });
}

export function useRetryInvoice() {
  return useInvoiceMutation(retryInvoice);
}

export function useCancelInvoice(id: string) {
  return useInvoiceMutation((reason: string) => cancelInvoice(id, reason));
}

export function useUpdateInvoice(id: string) {
  return useInvoiceMutation((body: UpdateInvoiceBody) => updateInvoice(id, body));
}

export function useAttachInvoice() {
  return useInvoiceMutation(attachInvoice);
}

export function useRemoveInvoice() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeInvoice,
    onSuccess: (invoice) => {
      queryClient.removeQueries({ queryKey: invoiceKeys.detail(invoice.id) });
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() }),
  });
}
