import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { SLOW_NOTICE_REFRESH_MS, isUnauthenticated } from "@/lib/query-client";

export const REOPENED_PERIODS_KEY = ["finance", "reopened-periods"] as const;

export function useReopenedPeriodsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: REOPENED_PERIODS_KEY,
    queryFn: async ({ signal }) => dataOf(await api.GET("/period-closes/reopened", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : SLOW_NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
