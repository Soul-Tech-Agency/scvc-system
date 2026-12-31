import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { fetchInvoices, invoiceKeys, type InvoiceListParams } from "@/lib/records/invoices";

export function useTicketNote(ticketId: string, enabled: boolean) {
  const params: InvoiceListParams = { ticket_id: ticketId, per_page: 1 };
  return useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    enabled,
  });
}

const PER_PAGE = 100;

export function useSaleNotes(ticketId: string, enabled: boolean) {
  return useQuery({
    queryKey: [...invoiceKeys.lists(), "sales-of-ticket", ticketId] as const,
    queryFn: async ({ signal }) => {
      const query = { ticket_id: ticketId, per_page: PER_PAGE };
      const { data: sales } = dataOf(await api.GET("/sales", { params: { query }, signal }));
      const notes = await Promise.all(
        sales
          .filter(({ status }) => status !== "canceled" && status !== "reverted")
          .map(async ({ id, buyer_name }) => {
            const { data } = await fetchInvoices({ operation: "sale", operation_id: id, per_page: PER_PAGE }, signal);
            return data.map((note) => ({ ...note, recipient_name: note.recipient_name ?? buyer_name }));
          }),
      );
      return notes.flat();
    },
    enabled,
  });
}
