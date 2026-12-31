import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { isUnauthenticated } from "@/lib/query-client";

export function useChangedMonthsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: ["finance", "changed-months"],
    queryFn: async ({ signal }) => dataOf(await api.GET("/period-closes/changed", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : 60_000),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
