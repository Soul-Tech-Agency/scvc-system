import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { ticketKeys } from "./keys";
import { settle, type Ticket } from "./tickets";

export type CoveringExit = components["schemas"]["CoveringExitData"];
export type CoveringExits = components["schemas"]["CoveringExitListBody"];
export type DoNotPost = components["schemas"]["TicketDoNotPostData"];
export type DoNotPostExit = components["schemas"]["TicketDoNotPostExitData"];
export type MarkDoNotPostBody = components["schemas"]["MarkDoNotPostBody"];

export async function fetchCoveringExits(id: string, signal?: AbortSignal): Promise<CoveringExits> {
  return dataOf(await api.GET("/tickets/{id}/covering-exits", { params: { path: { id } }, signal }));
}

export async function markDoNotPost(id: string, body: MarkDoNotPostBody): Promise<Ticket> {
  return dataOf(await api.POST("/tickets/{id}/do-not-post", { params: { path: { id } }, body })).data;
}

export async function undoDoNotPost(id: string, reason: string): Promise<Ticket> {
  return dataOf(await api.POST("/tickets/{id}/do-not-post/undo", { params: { path: { id } }, body: { reason } })).data;
}

export function useCoveringExits(id: string) {
  return useQuery({
    queryKey: ticketKeys.coveringExits(id),
    queryFn: ({ signal }) => fetchCoveringExits(id, signal),
    staleTime: 0,
    gcTime: 0,
  });
}

export function useMarkDoNotPost() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: MarkDoNotPostBody }) => markDoNotPost(id, body),
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}

export function useUndoDoNotPost() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => undoDoNotPost(id, reason),
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}
