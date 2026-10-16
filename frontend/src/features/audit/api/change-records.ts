import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { changeRecordKeys } from "./keys";
import type { ChangeRecord, ChangeRecordListParams, ChangeRecordPage } from "./types";

export async function fetchChangeRecords(
  params: ChangeRecordListParams,
  signal?: AbortSignal,
): Promise<ChangeRecordPage> {
  return dataOf(await api.GET("/change-records", { params: { query: params }, signal }));
}

export async function fetchChangeRecord(id: string, signal?: AbortSignal): Promise<ChangeRecord> {
  const result = await api.GET("/change-records/{id}", { params: { path: { id } }, signal });
  return dataOf(result).data;
}

export function changeRecordListQueryOptions(params: ChangeRecordListParams) {
  return queryOptions({
    queryKey: changeRecordKeys.list(params),
    queryFn: ({ signal }) => fetchChangeRecords(params, signal),
  });
}

export function changeRecordQueryOptions(id: string) {
  return queryOptions({
    queryKey: changeRecordKeys.detail(id),
    queryFn: ({ signal }) => fetchChangeRecord(id, signal),
  });
}

export function useChangeRecords(params: ChangeRecordListParams) {
  return useQuery({ ...changeRecordListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useChangeRecord(id: string) {
  return useQuery(changeRecordQueryOptions(id));
}
