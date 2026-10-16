import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { requestRecordKeys } from "./keys";
import type { RequestRecord, RequestRecordListParams, RequestRecordPage } from "./types";

export async function fetchRequestRecords(
  params: RequestRecordListParams,
  signal?: AbortSignal,
): Promise<RequestRecordPage> {
  return dataOf(await api.GET("/request-records", { params: { query: params }, signal }));
}

export async function fetchRequestRecord(id: string, signal?: AbortSignal): Promise<RequestRecord> {
  const result = await api.GET("/request-records/{id}", { params: { path: { id } }, signal });
  return dataOf(result).data;
}

export function requestRecordListQueryOptions(params: RequestRecordListParams) {
  return queryOptions({
    queryKey: requestRecordKeys.list(params),
    queryFn: ({ signal }) => fetchRequestRecords(params, signal),
  });
}

export function requestRecordQueryOptions(id: string) {
  return queryOptions({
    queryKey: requestRecordKeys.detail(id),
    queryFn: ({ signal }) => fetchRequestRecord(id, signal),
  });
}

export function useRequestRecords(params: RequestRecordListParams) {
  return useQuery({ ...requestRecordListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useRequestRecord(id: string) {
  return useQuery(requestRecordQueryOptions(id));
}
