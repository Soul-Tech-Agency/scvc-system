import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { isUnauthenticated } from "@/lib/query-client";

export const WITHHOLDING_NOTICES_REFRESH_MS = 60_000;

export const WITHHOLDING_NOTICES_KEY = ["finance", "withholding-notices"] as const;

export function useWithholdingNoticesQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: WITHHOLDING_NOTICES_KEY,
    queryFn: async ({ signal }) => dataOf(await api.GET("/withholding-notices", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : WITHHOLDING_NOTICES_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
