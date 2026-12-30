import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { isUnauthenticated } from "@/lib/query-client";

export type TimeClockNotices = components["schemas"]["TimeSheetNoticesBody"];

export const TIME_CLOCK_NOTICES_REFRESH_MS = 60_000;

export const TIME_CLOCK_NOTICES_KEY = ["staff", "time", "notices"] as const;

export function useTimeClockNoticesQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: TIME_CLOCK_NOTICES_KEY,
    queryFn: async ({ signal }) => dataOf(await api.GET("/time-sheets/notices", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : TIME_CLOCK_NOTICES_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
