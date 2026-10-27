import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { plantingCostKeys } from "./keys";

export type PlantingCosts = components["schemas"]["PlantingCostsData"];
export type PlantingExpense = components["schemas"]["PlantingExpenseData"];

export async function fetchPlantingCosts(id: string, signal?: AbortSignal): Promise<PlantingCosts> {
  return dataOf(await api.GET("/plantings/{id}/costs", { params: { path: { id } }, signal })).data;
}

export function plantingCostsQueryOptions(id: string) {
  return queryOptions({
    queryKey: plantingCostKeys.detail(id),
    queryFn: ({ signal }) => fetchPlantingCosts(id, signal),
  });
}
