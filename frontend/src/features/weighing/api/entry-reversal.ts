import { useInfiniteQuery, useMutation } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { ticketKeys } from "./keys";

export type EntryReversal = components["schemas"]["EntryReversalPreviewData"];
export type EntryReversalBlocker = components["schemas"]["EntryReversalBlockerData"];
export type EntryReversalUse = components["schemas"]["EntryReversalUseData"];

const USES_PER_PAGE = 20;

export async function fetchEntryReversal(
  movementId: string,
  page: number,
  signal?: AbortSignal,
): Promise<EntryReversal> {
  const params = { path: { id: movementId }, query: { page, per_page: USES_PER_PAGE } };
  return dataOf(await api.GET("/movements/{id}/reversal-preview", { params, signal })).data;
}

export async function acceptEntryReversal(movementId: string, previewToken: string): Promise<void> {
  await api.POST("/movements/{id}/reversal-acceptance", {
    params: { path: { id: movementId } },
    body: { preview_token: previewToken },
  });
}

export function useEntryReversal(movementId: string | null, enabled: boolean) {
  return useInfiniteQuery({
    queryKey: ticketKeys.entryReversal(movementId ?? ""),
    queryFn: ({ pageParam, signal }) => fetchEntryReversal(movementId ?? "", pageParam, signal),
    enabled: enabled && movementId !== null,
    initialPageParam: 1,
    getNextPageParam: ({ uses_total }, pages) =>
      pages.length * USES_PER_PAGE < (uses_total ?? 0) ? pages.length + 1 : undefined,
    staleTime: 0,
    gcTime: 0,
    retry: false,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
}

export function useAcceptEntryReversal() {
  return useMutation({
    mutationFn: ({ movementId, previewToken }: { movementId: string; previewToken: string }) =>
      acceptEntryReversal(movementId, previewToken),
  });
}
