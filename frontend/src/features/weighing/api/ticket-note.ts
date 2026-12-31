import { useQuery } from "@tanstack/react-query";

import { fetchInvoices, invoiceKeys, type InvoiceListParams } from "@/lib/records/invoices";

export function useTicketNote(ticketId: string, enabled: boolean) {
  const params: InvoiceListParams = { ticket_id: ticketId, per_page: 1 };
  return useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    enabled,
  });
}
