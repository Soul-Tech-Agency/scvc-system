import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { harvestComparisonKeys } from "./keys";

export type HarvestComparison = components["schemas"]["HarvestComparisonData"];
export type PlantingFigures = components["schemas"]["PlantingFiguresData"];
export type HarvestComparisonRow = components["schemas"]["HarvestComparisonRowData"];

export function harvestComparisonQueryOptions(harvestId: string) {
  return queryOptions({
    queryKey: harvestComparisonKeys.detail(harvestId),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/farming/reports/harvest", { params: { query: { harvest_id: harvestId } }, signal })).data,
  });
}

export function useHarvestComparison(harvestId: string | null) {
  return useQuery({
    ...harvestComparisonQueryOptions(harvestId ?? ""),
    enabled: harvestId !== null,
    placeholderData: keepPreviousData,
  });
}
