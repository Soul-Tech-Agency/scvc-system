import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { isUnauthenticated } from "@/lib/query-client";

const REFRESH_MS = 60_000;

export function useStockChangesQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: ["inventory", "stock-changes"],
    queryFn: async ({ signal }) => dataOf(await api.GET("/movements/changes", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
