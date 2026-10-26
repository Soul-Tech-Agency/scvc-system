import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { commissionKeys, type CommissionListParams } from "./keys";

export type Commission = components["schemas"]["CommissionData"];
export type CommissionPage = components["schemas"]["CommissionListBody"];
export type CommissionTotals = components["schemas"]["CommissionTotalsData"];

export async function fetchCommissions(params: CommissionListParams, signal?: AbortSignal): Promise<CommissionPage> {
  return dataOf(await api.GET("/commissions", { params: { query: params }, signal }));
}

export function commissionListQueryOptions(params: CommissionListParams) {
  return queryOptions({
    queryKey: commissionKeys.list(params),
    queryFn: ({ signal }) => fetchCommissions(params, signal),
  });
}

export function useCommissions(params: CommissionListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...commissionListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}
