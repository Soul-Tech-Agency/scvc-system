import { useQuery, type QueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { SLOW_NOTICE_REFRESH_MS, isUnauthenticated } from "@/lib/query-client";
import { ANOTHER_MODULE_WINDOW } from "@/lib/wait-window";

const WAITING_LOADS = { awaiting_contract: true, per_page: 1 };

export const WAITING_LOADS_KEY = ["finance", "contracts", "list", "waiting-loads"] as const;

export const WAITING_LOADS_PERMISSIONS = ["sale:read", "sale:update", "contract:read"] as const;

export function useWaitingLoadsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: WAITING_LOADS_KEY,
    queryFn: async ({ signal }) => dataOf(await api.GET("/sales", { params: { query: WAITING_LOADS }, signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : SLOW_NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}

export function refreshWaitingLoads(queryClient: QueryClient): void {
  const read = () => void queryClient.invalidateQueries({ queryKey: WAITING_LOADS_KEY });
  read();
  setTimeout(read, ANOTHER_MODULE_WINDOW.intervalMs);
}
