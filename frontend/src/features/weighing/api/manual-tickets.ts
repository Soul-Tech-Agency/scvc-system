import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import { manualTicketKeys, ticketKeys } from "./keys";
import type {
  DuplicateCheck,
  DuplicateCheckBody,
  ManualPaths,
  ManualTicketBody,
  ManualTicketFields,
} from "./manual-contract";
import type { Ticket } from "./tickets";

export type ManualTicket = Ticket & ManualTicketFields;

const manualApi = createApiClient<ManualPaths>(API_BASE_URL);

export async function registerManualTicket(body: ManualTicketBody): Promise<ManualTicket> {
  return dataOf(await manualApi.POST("/manual-tickets", { body })).data;
}

export async function checkDuplicates(body: DuplicateCheckBody, signal?: AbortSignal): Promise<DuplicateCheck> {
  return dataOf(await manualApi.POST("/manual-tickets/duplicate-check", { body, signal })).data;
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
