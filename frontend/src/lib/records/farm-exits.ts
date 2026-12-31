import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { periodApiParams, todayInBrasilia } from "@/lib/period";
import { SLOW_NOTICE_REFRESH_MS, isUnauthenticated } from "@/lib/query-client";

export type GrainMerchantExits = components["schemas"]["GrainMerchantExitsData"];
export type GrainMerchantExitLine = components["schemas"]["GrainMerchantExitData"];
export type FarmExitsParams = NonNullable<
  operations["inventory_movement_at_grain_merchants"]["parameters"]["query"]
>;

export const farmExitKeys = {
  all: ["farm-exits"] as const,
  list: (params: FarmExitsParams) => [...farmExitKeys.all, "list", params] as const,
  recent: () => [...farmExitKeys.all, "recent"] as const,
};

export async function fetchFarmExits(
  params: FarmExitsParams,
  signal?: AbortSignal,
): Promise<GrainMerchantExits[]> {
  return dataOf(await api.GET("/movements/at-grain-merchants", { params: { query: params }, signal })).data;
}

function countsOf(merchants: GrainMerchantExits[]) {
  let recent = 0;
  const standing = new Map<string, number>();
  for (const { name, status, recent_count, standing_count } of merchants) {
    if (status !== "ok") continue;
    recent += recent_count ?? 0;
    standing.set(name, (standing.get(name) ?? 0) + (standing_count ?? 0));
  }
  return { recent, standing: [...standing] };
}

export function useFarmExitCounts(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: farmExitKeys.recent(),
    queryFn: ({ signal }) =>
      fetchFarmExits(periodApiParams({ preset: "hoje", from: null, to: null }, todayInBrasilia()), signal),
    select: countsOf,
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : SLOW_NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
