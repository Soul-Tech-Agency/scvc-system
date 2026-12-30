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

/** Every commission of one broker's contract link: the oldest open ones may be past the first page. */
export function useBrokerageCommissions(brokerageId: string) {
  const params = { brokerage_id: brokerageId, per_page: 100 };
  return useQuery({
    queryKey: [...commissionKeys.list(params), "every page"],
    queryFn: async ({ signal }) => {
      const rows: Commission[] = [];
      for (let page = 1; ; page++) {
        const { data, meta } = await fetchCommissions({ ...params, page }, signal);
        rows.push(...data);
        if (data.length === 0 || rows.length >= meta.total) return rows;
      }
    },
  });
}
