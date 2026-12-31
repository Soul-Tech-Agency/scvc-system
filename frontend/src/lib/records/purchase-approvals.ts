import { queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { isUnauthenticated } from "@/lib/query-client";

const PURCHASE_APPROVALS_REFRESH_MS = 60_000;

const IN_APPROVAL = { status: "awaiting_approval,approved,rejected", per_page: 100 };

export const PURCHASE_APPROVALS_KEY = ["procurement", "purchase-requests", "list", IN_APPROVAL] as const;

export function procurementSettingsQueryOptions() {
  return queryOptions({
    queryKey: ["procurement", "settings"],
    queryFn: async ({ signal }) => dataOf(await api.GET("/procurement/settings", { signal })).data,
    refetchInterval: ({ state: { error } }) =>
      error && !isUnauthenticated(error) ? PURCHASE_APPROVALS_REFRESH_MS : false,
  });
}

export function usePurchaseApprovalsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: PURCHASE_APPROVALS_KEY,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/purchase-requests", { params: { query: IN_APPROVAL }, signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : PURCHASE_APPROVALS_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
