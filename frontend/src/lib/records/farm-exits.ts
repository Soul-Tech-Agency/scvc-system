import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { periodApiParams, todayInBrasilia } from "@/lib/period";
import { isUnauthenticated } from "@/lib/query-client";

export type GrainMerchantExits = components["schemas"]["GrainMerchantExitsData"];
export type GrainMerchantExitLine = components["schemas"]["GrainMerchantExitData"];
export type FarmExitsParams = NonNullable<
  operations["inventory_movement_at_grain_merchants"]["parameters"]["query"]
>;

const REFRESH_MS = 300_000;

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

export function useFarmExitCounts(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: farmExitKeys.recent(),
    queryFn: ({ signal }) =>
      fetchFarmExits(periodApiParams({ preset: "hoje", from: null, to: null }, todayInBrasilia()), signal),
    select: (merchants) => ({
      recent: merchants.reduce((sum, { recent_count }) => sum + (recent_count ?? 0), 0),
      standing: merchants.reduce((sum, { standing_count }) => sum + (standing_count ?? 0), 0),
    }),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
