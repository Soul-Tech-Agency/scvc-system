import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { partnerListQueryOptions } from "@/lib/records/partners";

import { operationKeys } from "./operations";
import { CHOICES_PER_PAGE, usePartnerFirst } from "./partner-first";

export type ExitTicket = components["schemas"]["TicketData"];

const PARTNER_TYPES = { inbound: "producer", outbound: "customer" } as const;

type TicketDirection = keyof typeof PARTNER_TYPES;

export function useNotePartner(document: string | null) {
  const canRead = useCan("partner:read");
  return useQuery({
    ...partnerListQueryOptions({ search: document ?? "", per_page: 5 }),
    select: ({ data }) =>
      data.find((partner) => partner.document === document || partner.matched_document !== null)?.id ?? null,
    enabled: canRead && document !== null,
  });
}

export function useTicketsOf(
  direction: TicketDirection,
  partnerId: string | null,
  search: string,
  { enabled }: { enabled: boolean },
) {
  const partnerType = PARTNER_TYPES[direction];
  return usePartnerFirst<ExitTicket>({
    queryKey: operationKeys.tickets(direction, partnerId, search),
    hasPartner: partnerId !== null,
    fetchPage: async ({ ofPartner, page }, signal) =>
      dataOf(
        await api.GET("/tickets", {
          params: {
            query: {
              direction,
              ...(ofPartner && partnerId !== null ? { partner_id: partnerId, partner_type: partnerType } : {}),
              ...(search ? { search } : {}),
              page,
              per_page: CHOICES_PER_PAGE,
            },
          },
          signal,
        }),
      ),
    keep: (ticket, ofPartner) =>
      ofPartner ||
      partnerId === null ||
      !ticket.participants.some((item) => item.partner_type === partnerType && item.partner_id === partnerId),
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
