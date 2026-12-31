import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { fetchInvoices, invoiceKeys, type InvoiceListParams } from "@/lib/records/invoices";

import type { Purchase } from "../api/purchases";
import { useTitle } from "../api/titles";

export type PurchaseNote = "reading" | "linked" | "on_bill" | "none";

export function usePurchaseNote(purchase: Purchase): PurchaseNote {
  const canReadNotes = useCan("invoice:read");
  const canReadTitles = useCan("title:read");
  const params: InvoiceListParams = {
    operation: "purchase",
    operation_id: purchase.id,
    direction: "received",
    per_page: 100,
  };
  const { data: notes } = useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    enabled: canReadNotes,
  });
  const arrivedLate = Boolean(purchase.late_note);
  const hasLiveBill = purchase.title_id !== null && purchase.title_status !== "reversed";
  const asksBill = notes?.data.length === 0 && !arrivedLate && canReadTitles && hasLiveBill;
  const bill = useTitle(purchase.title_id ?? "", { enabled: asksBill });
  if (!notes) return "none";
  if (notes.data.length > 0) return "linked";
  if (arrivedLate) return "on_bill";
  if (!asksBill) return "none";
  if (bill.isPending) return "reading";
  return bill.data?.indicators?.missing_invoice === false ? "on_bill" : "none";
}
