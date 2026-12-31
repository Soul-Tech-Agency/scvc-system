import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { SLOW_NOTICE_REFRESH_MS, isUnauthenticated } from "@/lib/query-client";

export const CONTRACT_NOTICES_KEY = ["finance", "contracts", "notices"] as const;

export function useContractNoticesQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: CONTRACT_NOTICES_KEY,
    queryFn: async ({ signal }) => dataOf(await api.GET("/contracts/notices", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : SLOW_NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}

export async function markContractNoticeSeen({ id, ...body }: { id: string; kind: string; quantity?: number | null }) {
  await api.POST("/contracts/{id}/notice-seen", { params: { path: { id } }, body });
}
