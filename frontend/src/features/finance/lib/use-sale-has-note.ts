import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { fetchInvoices, invoiceKeys, isHomologation, issueStatusOf, type InvoiceListParams } from "@/lib/records/invoices";

export function useSaleHasNote(saleId: string): boolean | undefined {
  const canRead = useCan("invoice:read");
  const params: InvoiceListParams = { operation: "sale", operation_id: saleId, per_page: 100 };
  const { data } = useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    enabled: canRead,
  });
  return data?.data.some((invoice) => {
    const status = issueStatusOf(invoice);
    return !isHomologation(invoice) && (status === "processing" || status === "authorized");
  });
}
