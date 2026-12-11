import { FINANCE_SCOPE } from "../../api/keys";

import type { PurchaseTicketParams } from "./types";

const all = [FINANCE_SCOPE, "split"] as const;

export const splitKeys = {
  all,
  suggestion: (saleId: string) => [...all, "sale-suggestion", saleId] as const,
  purchaseSplit: (ticketId: string) => [...all, "purchase-split", ticketId] as const,
  purchaseTickets: (params: PurchaseTicketParams) => [...all, "purchase-tickets", params] as const,
};
