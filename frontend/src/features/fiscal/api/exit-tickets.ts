import { useInfiniteQuery, useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { partnerListQueryOptions } from "@/lib/records/partners";

import { operationKeys } from "./operations";

export type ExitTicket = components["schemas"]["TicketData"];

export const EXITS_PER_PAGE = 20;

type ExitCursor = { ofBuyer: boolean; page: number };

function isOfBuyer(ticket: ExitTicket, buyerId: string | null): boolean {
  return (
    buyerId !== null &&
    ticket.participants.some((item) => item.partner_type === "customer" && item.partner_id === buyerId)
  );
}

async function fetchExitTickets(
  buyerId: string | null,
  search: string,
  start: ExitCursor,
  signal: AbortSignal,
): Promise<{ tickets: ExitTicket[]; next: ExitCursor | null }> {
  const tickets: ExitTicket[] = [];
  let next: ExitCursor | null = start;
  while (next !== null && tickets.length < EXITS_PER_PAGE) {
    const { ofBuyer, page }: ExitCursor = next;
    const { data, meta } = dataOf(
      await api.GET("/tickets", {
        params: {
          query: {
            direction: "outbound",
            ...(ofBuyer && buyerId !== null ? { partner_id: buyerId, partner_type: "customer" } : {}),
            ...(search ? { search } : {}),
            page,
            per_page: EXITS_PER_PAGE,
          },
        },
        signal,
      }),
    );
    tickets.push(...(ofBuyer ? data : data.filter((ticket) => !isOfBuyer(ticket, buyerId))));
    if (page * EXITS_PER_PAGE < meta.total) next = { ofBuyer, page: page + 1 };
    else next = ofBuyer ? { ofBuyer: false, page: 1 } : null;
  }
  return { tickets, next };
}

export function useNoteBuyer(document: string | null) {
  const canRead = useCan("partner:read");
  return useQuery({
    ...partnerListQueryOptions({ search: document ?? "", per_page: 5 }),
    select: ({ data }) =>
      data.find((partner) => partner.document === document || partner.matched_document !== null)?.id ?? null,
    enabled: canRead && document !== null,
  });
}

export function useExitTickets(buyerId: string | null, search: string, { enabled }: { enabled: boolean }) {
  return useInfiniteQuery({
    queryKey: operationKeys.exits(buyerId, search),
    queryFn: ({ pageParam, signal }) => fetchExitTickets(buyerId, search, pageParam, signal),
    initialPageParam: { ofBuyer: buyerId !== null, page: 1 },
    getNextPageParam: ({ next }) => next,
    select: ({ pages }) => [
      ...new Map(pages.flatMap(({ tickets }) => tickets).map((ticket) => [ticket.id, ticket])).values(),
    ],
    enabled,
  });
}

export function useTicketSales(ticketId: string | null) {
  return useQuery({
    queryKey: operationKeys.ofTicket(ticketId ?? ""),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET("/sales", { params: { query: { ticket_id: ticketId ?? "", per_page: 100 } }, signal }),
      ).data,
    select: (sales) => sales.filter(({ status }) => status !== "canceled" && status !== "reverted"),
    enabled: ticketId !== null,
  });
}
