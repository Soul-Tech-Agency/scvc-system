import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { refreshWaitingLoads } from "@/lib/records/waiting-loads";
import type { WaitedQuery } from "@/lib/wait-window";

import { SITUATION_PARAMS, type Situation } from "../lib/labels";
import { manualTicketKeys, scaleReviewKeys, ticketKeys, type TicketListParams } from "./keys";

export type Ticket = components["schemas"]["TicketData"];
export type TicketPage = components["schemas"]["TicketListBody"];
export type TicketProduct = components["schemas"]["TicketProductData"];
export type TicketParticipant = components["schemas"]["TicketParticipantData"];
export type TicketDiscount = components["schemas"]["TicketDiscountData"];
export type TicketCorrection = components["schemas"]["TicketCorrectionData"];
export type StockStatus = components["schemas"]["StockStatusData"];
export type Direction = components["schemas"]["DirectionData"];
export type UpdateTicketBody = components["schemas"]["UpdateTicketBody"];
export type RepostTicketBody = components["schemas"]["RepostTicketBody"];
export type TicketLinks = components["schemas"]["TicketLinkListBody"] & { undo_refused?: string | null };

export type { TicketListParams };

export async function fetchTickets(params: TicketListParams, signal?: AbortSignal): Promise<TicketPage> {
  return dataOf(await api.GET("/tickets", { params: { query: params }, signal }));
}

export async function fetchTicket(id: string, signal?: AbortSignal): Promise<Ticket> {
  return dataOf(await api.GET("/tickets/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateTicket(id: string, body: UpdateTicketBody): Promise<Ticket> {
  return dataOf(await api.PATCH("/tickets/{id}", { params: { path: { id } }, body })).data;
}

export async function repostTicket(id: string, body: RepostTicketBody): Promise<Ticket> {
  return dataOf(await api.POST("/tickets/{id}/repost", { params: { path: { id } }, body })).data;
}

export async function revertTicket(id: string, reason: string): Promise<Ticket> {
  return dataOf(await api.POST("/tickets/{id}/revert", { params: { path: { id } }, body: { reason } })).data;
}

export async function fetchTicketLinks(id: string, signal?: AbortSignal): Promise<TicketLinks> {
  return dataOf(await api.GET("/tickets/{id}/links", { params: { path: { id } }, signal }));
}

export function useTicketLinks(id: string, enabled: boolean) {
  return useQuery({
    queryKey: ticketKeys.links(id),
    queryFn: ({ signal }) => fetchTicketLinks(id, signal),
    enabled,
    staleTime: 0,
    gcTime: 0,
  });
}

export async function removeTicket(id: string, reason: string): Promise<Ticket> {
  return dataOf(await api.DELETE("/tickets/{id}", { params: { path: { id } }, body: { reason } })).data;
}

export function ticketListQueryOptions(params: TicketListParams) {
  return queryOptions({
    queryKey: ticketKeys.list(params),
    queryFn: ({ signal }) => fetchTickets(params, signal),
  });
}

export function ticketQueryOptions(id: string) {
  return queryOptions({
    queryKey: ticketKeys.detail(id),
    queryFn: ({ signal }) => fetchTicket(id, signal),
  });
}

export function ticketCountQueryOptions(situation: Situation) {
  return queryOptions({
    queryKey: ticketKeys.count(situation),
    queryFn: async ({ signal }) =>
      (await fetchTickets({ ...SITUATION_PARAMS[situation], per_page: 1 }, signal)).meta.total,
  });
}

export function useTickets(params: TicketListParams) {
  return useQuery({ ...ticketListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useTicketCount(situation: Situation) {
  return useQuery(ticketCountQueryOptions(situation));
}

export function useTicket(
  id: string,
  refetchInterval?: (query: WaitedQuery<Ticket>) => number | false,
) {
  return useQuery({ ...ticketQueryOptions(id), refetchInterval });
}

export function settle(queryClient: QueryClient, ticket: Ticket) {
  queryClient.setQueryData(ticketKeys.detail(ticket.id), ticket);
  void queryClient.invalidateQueries({ queryKey: ticketKeys.details() });
  refreshWaitingLoads(queryClient);
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: ticketKeys.lists() }),
    queryClient.invalidateQueries({ queryKey: ticketKeys.counts() }),
    queryClient.invalidateQueries({ queryKey: scaleReviewKeys.summary() }),
    queryClient.invalidateQueries({ queryKey: manualTicketKeys.all }),
  ]);
}

export function useUpdateTicket() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateTicketBody }) => updateTicket(id, body),
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}

export function useRepostTicket() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: RepostTicketBody }) => repostTicket(id, body),
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}

export function useRevertTicket() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => revertTicket(id, reason),
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}

export function useRemoveTicket() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => removeTicket(id, reason),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: ticketKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: ticketKeys.counts() }),
        queryClient.invalidateQueries({ queryKey: scaleReviewKeys.summary() }),
      ]),
  });
}
