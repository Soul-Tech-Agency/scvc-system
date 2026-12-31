import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { SLOW_NOTICE_REFRESH_MS, isUnauthenticated } from "@/lib/query-client";

export function useChangedMonthsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: ["finance", "changed-months"],
    queryFn: async ({ signal }) => dataOf(await api.GET("/period-closes/changed", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : SLOW_NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
