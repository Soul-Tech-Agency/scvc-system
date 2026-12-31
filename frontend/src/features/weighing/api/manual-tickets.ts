import { queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import { refreshWaitingLoads } from "@/lib/records/waiting-loads";

import type { DuplicateCheck, DuplicateCheckBody, ManualTicketBody } from "../lib/manual-ticket";
import { manualTicketKeys, scaleReviewKeys, ticketKeys } from "./keys";
import type { Ticket } from "./tickets";

export const REGISTER_MANUAL_TICKET_PATH = "/manual-tickets";

export type ManualTicket = Ticket;
export type SavedManualTicket = { ticket: ManualTicket; alreadySaved: boolean };

export async function registerManualTicket(
  body: ManualTicketBody,
  key: string,
  companyId?: string,
): Promise<SavedManualTicket> {
  const result = await api.POST(REGISTER_MANUAL_TICKET_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { ticket: dataOf(result).data, alreadySaved: result.response.status === 200 };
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

function refreshAfterRegister(queryClient: QueryClient) {
  refreshWaitingLoads(queryClient);
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: ticketKeys.lists() }),
    queryClient.invalidateQueries({ queryKey: ticketKeys.counts() }),
    queryClient.invalidateQueries({ queryKey: scaleReviewKeys.summary() }),
    queryClient.invalidateQueries({ queryKey: manualTicketKeys.all }),
  ]);
}

export function useRegisterManualTicket({ cacheDetail = true }: { cacheDetail?: boolean } = {}) {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_MANUAL_TICKET_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: ManualTicketBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerManualTicket(body, key, companyId), answerLost)),
    onSuccess: ({ ticket, alreadySaved }) => {
      if (cacheDetail && !alreadySaved) queryClient.setQueryData(ticketKeys.detail(ticket.id), ticket);
      return refreshAfterRegister(queryClient);
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterRegister(queryClient);
    },
  });
}
