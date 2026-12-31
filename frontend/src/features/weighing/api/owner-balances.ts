import { useQuery } from "@tanstack/react-query";

import { stockBalanceListQueryOptions } from "@/lib/records/stock-balances";

import { participantOf } from "../lib/ticket-view";
import type { Ticket } from "./tickets";

export function useOwnerBalances(ticket: Ticket, enabled: boolean) {
  const producer = participantOf(ticket, "producer");
  const productId = ticket.product?.product_id ?? null;
  const owner = producer?.own_stock
    ? { company_stock: true }
    : producer?.partner_id
      ? { owner_id: producer.partner_id }
      : null;
  return useQuery({
    ...stockBalanceListQueryOptions({
      product_id: productId ?? "",
      ...owner,
      include_zero: true,
      per_page: 100,
    }),
    gcTime: 0,
    enabled: enabled && productId !== null && owner !== null,
  });
}
