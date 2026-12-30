import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { isUnauthenticated } from "@/lib/query-client";

const REFRESH_MS = 60_000;

export function usePaymentAccountChangesQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: ["party", "payment-account-changes"],
    queryFn: async ({ signal }) => dataOf(await api.GET("/payment-account-changes", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
