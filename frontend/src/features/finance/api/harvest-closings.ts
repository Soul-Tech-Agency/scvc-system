import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import type { WaitedQuery } from "@/lib/wait-window";

import { harvestClosingKeys, harvestPositionKeys } from "./keys";

export type HarvestClosing = components["schemas"]["HarvestClosingData"];
export type HarvestClosingPage = components["schemas"]["HarvestClosingListBody"];
export type HarvestClosingPreview = components["schemas"]["HarvestClosingPreviewData"];
export type ClosingProduct = components["schemas"]["ClosingProductData"];
export type PreviewProduct = components["schemas"]["PreviewProductData"];
export type ClosingTicket = components["schemas"]["ClosingTicketData"];
export type CloseHarvestBody = components["schemas"]["CloseHarvestBody"];

export const HISTORY_PAGE_SIZE = 100;

export async function fetchHarvestClosingPreview(harvestId: string, signal?: AbortSignal): Promise<HarvestClosingPreview> {
  return dataOf(
    await api.GET("/harvest-closings/preview", { params: { query: { harvest_id: harvestId } }, signal }),
  ).data;
}

export async function fetchHarvestClosing(id: string, signal?: AbortSignal): Promise<HarvestClosing> {
  return dataOf(await api.GET("/harvest-closings/{id}", { params: { path: { id } }, signal })).data;
}

export async function fetchHarvestClosings(
  harvestId: string,
  perPage: number,
  signal?: AbortSignal,
): Promise<HarvestClosingPage> {
  return dataOf(
    await api.GET("/harvest-closings", { params: { query: { harvest_id: harvestId, per_page: perPage } }, signal }),
  );
}

export async function closeHarvest(body: CloseHarvestBody): Promise<HarvestClosing> {
  return dataOf(await api.POST("/harvest-closings", { body })).data;
}

export async function reopenHarvestClosing({ id, reason }: { id: string; reason: string }): Promise<HarvestClosing> {
  return dataOf(await api.POST("/harvest-closings/{id}/reopen", { params: { path: { id } }, body: { reason } })).data;
}

export function useHarvestClosingPreview(harvestId: string) {
  return useQuery({
    queryKey: harvestClosingKeys.preview(harvestId),
    queryFn: ({ signal }) => fetchHarvestClosingPreview(harvestId, signal),
    retry: false,
  });
}

export function useHarvestClosing(
  id: string,
  refetchInterval?: (query: WaitedQuery<HarvestClosing>) => number | false,
) {
  return useQuery({
    queryKey: harvestClosingKeys.detail(id),
    queryFn: ({ signal }) => fetchHarvestClosing(id, signal),
    refetchInterval,
    refetchIntervalInBackground: false,
  });
}

export function useHarvestClosings(harvestId: string | null, perPage: number, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: harvestClosingKeys.list(harvestId ?? "", perPage),
    queryFn: ({ signal }) => fetchHarvestClosings(harvestId ?? "", perPage, signal),
    enabled: enabled && harvestId !== null,
    retry: false,
  });
}

function refreshClosings(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: harvestClosingKeys.all }),
    queryClient.invalidateQueries({ queryKey: harvestPositionKeys.all }),
  ]);
}

export function useCloseHarvest() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: closeHarvest,
    onSuccess: (closing) => {
      queryClient.setQueryData(harvestClosingKeys.detail(closing.id), closing);
      queryClient.removeQueries({ queryKey: harvestClosingKeys.preview(closing.harvest_id) });
      return refreshClosings(queryClient);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useReopenHarvestClosing() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: reopenHarvestClosing,
    onSuccess: (closing) => {
      queryClient.setQueryData(harvestClosingKeys.detail(closing.id), closing);
      return refreshClosings(queryClient);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
