import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { harvestComparisonKeys, harvestRecordKeys, plantingCostKeys, type HarvestRecordListParams } from "./keys";

export type HarvestRecord = components["schemas"]["HarvestRecordData"];
export type HarvestRecordPage = components["schemas"]["HarvestRecordListBody"];
export type RegisterHarvestRecordBody = components["schemas"]["RegisterHarvestRecordBody"];
export type UpdateHarvestRecordBody = components["schemas"]["UpdateHarvestRecordBody"];

export async function fetchHarvestRecords(
  params: HarvestRecordListParams,
  signal?: AbortSignal,
): Promise<HarvestRecordPage> {
  return dataOf(await api.GET("/harvest-records", { params: { query: params }, signal }));
}

export async function fetchHarvestRecord(id: string, signal?: AbortSignal): Promise<HarvestRecord> {
  return dataOf(await api.GET("/harvest-records/{id}", { params: { path: { id } }, signal })).data;
}

export function harvestRecordListQueryOptions(params: HarvestRecordListParams) {
  return queryOptions({
    queryKey: harvestRecordKeys.list(params),
    queryFn: ({ signal }) => fetchHarvestRecords(params, signal),
  });
}

export function harvestRecordQueryOptions(id: string) {
  return queryOptions({
    queryKey: harvestRecordKeys.detail(id),
    queryFn: ({ signal }) => fetchHarvestRecord(id, signal),
  });
}

export function useHarvestRecords(params: HarvestRecordListParams, enabled = true) {
  return useQuery({ ...harvestRecordListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

function useInvalidateAfterChange() {
  const queryClient = useQueryClient();
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: harvestRecordKeys.lists() }),
      queryClient.invalidateQueries({ queryKey: plantingCostKeys.all }),
      queryClient.invalidateQueries({ queryKey: harvestComparisonKeys.all }),
    ]);
}

export function useRegisterHarvestRecord() {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateAfterChange();
  return useMutation({
    mutationFn: async (body: RegisterHarvestRecordBody) =>
      dataOf(await api.POST("/harvest-records", { body })).data,
    onSuccess: (record) => {
      queryClient.setQueryData(harvestRecordKeys.detail(record.id), record);
      return invalidate();
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateHarvestRecord(id: string) {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateAfterChange();
  return useMutation({
    mutationFn: async (body: UpdateHarvestRecordBody) =>
      dataOf(await api.PATCH("/harvest-records/{id}", { params: { path: { id } }, body })).data,
    onSuccess: (record) => {
      queryClient.setQueryData(harvestRecordKeys.detail(record.id), record);
      return invalidate();
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveHarvestRecord() {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateAfterChange();
  return useMutation({
    mutationFn: async (id: string) => {
      dataOf(await api.DELETE("/harvest-records/{id}", { params: { path: { id } } }));
    },
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: harvestRecordKeys.detail(id) });
      return invalidate();
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
