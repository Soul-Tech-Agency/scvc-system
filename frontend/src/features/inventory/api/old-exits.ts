import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type OldExits = components["schemas"]["OldExitsData"];
export type OldExit = components["schemas"]["OldExitData"];
export type KeptOldExit = components["schemas"]["KeptOldExitData"];
export type OldExitBalance = components["schemas"]["OldExitBalanceData"];
export type OldExitClosing = components["schemas"]["OldExitClosingData"];

export const oldExitKeys = { all: ["old-exits"] as const };

export function useOldExits() {
  return useQuery({
    queryKey: oldExitKeys.all,
    queryFn: async ({ signal }) => dataOf(await api.GET("/movements/old-exits", { signal })).data,
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: false,
  });
}
