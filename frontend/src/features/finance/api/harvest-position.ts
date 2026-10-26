import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { harvestPositionKeys } from "./keys";

export type HarvestPosition = components["schemas"]["HarvestPositionData"];
export type OwnerBalance = components["schemas"]["OwnerBalanceData"];
export type ProductPosition = components["schemas"]["ProductPositionData"];

export async function fetchHarvestPosition(harvestId: string, signal?: AbortSignal): Promise<HarvestPosition> {
  const result = await api.GET("/finance/reports/harvest-position", {
    params: { query: { harvest_id: harvestId } },
    signal,
  });
  return dataOf(result).data;
}

export function useHarvestPosition(harvestId: string | null) {
  return useQuery({
    queryKey: harvestPositionKeys.detail(harvestId ?? ""),
    queryFn: ({ signal }) => fetchHarvestPosition(harvestId ?? "", signal),
    enabled: harvestId !== null,
    placeholderData: keepPreviousData,
  });
}
