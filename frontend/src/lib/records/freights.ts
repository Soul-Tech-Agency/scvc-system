import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type TicketFreight = components["schemas"]["FreightData"];

export const ticketFreightKeys = {
  all: ["ticket-freight"] as const,
  detail: (ticketId: string) => [...ticketFreightKeys.all, ticketId] as const,
};

export async function fetchTicketFreight(ticketId: string, signal?: AbortSignal): Promise<TicketFreight | null> {
  const result = await api.GET("/freights", {
    params: { query: { ticket_id: ticketId, per_page: 1 } },
    signal,
  });
  return dataOf(result).data[0] ?? null;
}

export function ticketFreightQueryOptions(ticketId: string) {
  return queryOptions({
    queryKey: ticketFreightKeys.detail(ticketId),
    queryFn: ({ signal }) => fetchTicketFreight(ticketId, signal),
  });
}
