import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { receivingCapacityKeys } from "./keys";

export type ReceivingCapacity = components["schemas"]["ReceivingCapacityData"];

export const RECEIVING_CAPACITY_REFRESH_MS = 60_000;

export async function fetchReceivingCapacity(signal?: AbortSignal): Promise<ReceivingCapacity> {
  return dataOf(await api.GET("/finance/reports/receiving-capacity", { signal })).data;
}

export function useReceivingCapacity({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: receivingCapacityKeys.all,
    queryFn: ({ signal }) => fetchReceivingCapacity(signal),
    enabled,
    refetchInterval: RECEIVING_CAPACITY_REFRESH_MS,
    refetchOnWindowFocus: true,
  });
}
