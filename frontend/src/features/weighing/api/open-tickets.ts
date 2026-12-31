import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { isForbidden } from "../lib/page-errors";
import { openTicketKeys } from "./keys";

export type OpenTicket = components["schemas"]["OpenTicketData"];
export type OpenTicketPage = components["schemas"]["OpenTicketListBody"];

export const OPEN_TICKETS_SHOWN = 100;
const REFETCH_EVERY = 30_000;

export async function fetchOpenTickets(signal?: AbortSignal): Promise<OpenTicketPage> {
  return dataOf(await api.GET("/open-tickets", { params: { query: { per_page: OPEN_TICKETS_SHOWN } }, signal }));
}

export function useOpenTickets() {
  return useQuery({
    queryKey: openTicketKeys.all,
    queryFn: ({ signal }) => fetchOpenTickets(signal),
    refetchInterval: (query) => (isForbidden(query.state.error) ? false : REFETCH_EVERY),
    refetchIntervalInBackground: false,
    refetchOnWindowFocus: (query) => (isForbidden(query.state.error) ? false : "always"),
  });
}
