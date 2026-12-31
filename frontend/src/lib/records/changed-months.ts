import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { SLOW_NOTICE_REFRESH_MS, isUnauthenticated } from "@/lib/query-client";

export const CHANGED_MONTHS_KEY = ["finance", "changed-months"] as const;

export function useChangedMonthsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: CHANGED_MONTHS_KEY,
    queryFn: async ({ signal }) => dataOf(await api.GET("/period-closes/changed", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : SLOW_NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
