import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { fetchInvoices, invoiceKeys, issueStatusOf, type Invoice, type InvoiceListParams } from "@/lib/records/invoices";

export function useTicketNote(ticketId: string, enabled: boolean) {
  const params: InvoiceListParams = { ticket_id: ticketId, per_page: 1 };
  return useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    enabled,
  });
}

export type PurchaseOfNote = (note: Invoice) => { id: string | null } | null | undefined;

export function useTiedNote(ticketId: string, enabled: boolean) {
  const list = useTicketNote(ticketId, enabled);
  const tied = list.data?.meta.total === 1 ? list.data.data.at(0) : undefined;
  const id = tied?.id ?? "";
  const note = useQuery({
    queryKey: invoiceKeys.detail(id),
    queryFn: async ({ signal }) => dataOf(await api.GET("/invoices/{id}", { params: { path: { id } }, signal })).data,
    enabled: enabled && tied !== undefined,
  });
  return { note: note.data, isReading: enabled && (list.isLoading || note.isLoading) };
}

const PER_PAGE = 100;

function stillCounts(note: Invoice): boolean {
  const status = issueStatusOf(note);
  return status === null || status === "processing" || status === "authorized";
}

export function useSaleNotes(ticketId: string, enabled: boolean) {
  return useQuery({
    queryKey: [...invoiceKeys.lists(), "sales-of-ticket", ticketId] as const,
    queryFn: async ({ signal }) => {
      const query = { ticket_id: ticketId, per_page: PER_PAGE };
      const { data: sales } = dataOf(await api.GET("/sales", { params: { query }, signal }));
      const notes = await Promise.all(
        sales.map(async ({ id, buyer_name, status }) => {
          const { data } = await fetchInvoices({ operation: "sale", operation_id: id, per_page: PER_PAGE }, signal);
          const undone = status === "canceled" || status === "reverted";
          return data
            .filter((note) => !undone || stillCounts(note))
            .map((note) => ({ ...note, recipient_name: note.recipient_name ?? buyer_name, undone }));
        }),
      );
      return notes.flat();
    },
    enabled,
  });
}
