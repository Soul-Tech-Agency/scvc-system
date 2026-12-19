import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import type { DuplicateCheck, DuplicateCheckBody, ManualTicketBody } from "../lib/manual-ticket";
import { manualTicketKeys, ticketKeys } from "./keys";
import type { Ticket } from "./tickets";

export type ManualTicket = Ticket;

export async function registerManualTicket(body: ManualTicketBody): Promise<ManualTicket> {
  return dataOf(await api.POST("/manual-tickets", { body })).data;
}

export async function checkDuplicates(body: DuplicateCheckBody, signal?: AbortSignal): Promise<DuplicateCheck> {
  return dataOf(await api.POST("/manual-tickets/duplicate-check", { body, signal })).data;
}

export function duplicateCheckQueryOptions(body: DuplicateCheckBody) {
  return queryOptions({
    queryKey: manualTicketKeys.duplicates(body),
    queryFn: ({ signal }) => checkDuplicates(body, signal),
    retry: false,
  });
}

export function useDuplicateCheck(body: DuplicateCheckBody | null) {
  return useQuery({
    ...duplicateCheckQueryOptions(
      body ?? { tractor_plate: "", direction: "inbound", second_weighing_at: "" },
    ),
    enabled: body !== null,
  });
}

export function useRegisterManualTicket({ cacheDetail = true }: { cacheDetail?: boolean } = {}) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerManualTicket,
    onSuccess: (ticket) => {
      if (cacheDetail) queryClient.setQueryData(ticketKeys.detail(ticket.id), ticket);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: ticketKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: ticketKeys.counts() }),
        queryClient.invalidateQueries({ queryKey: manualTicketKeys.all }),
      ]);
    },
  });
}
