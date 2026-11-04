import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "./scope";

export type Planting = components["schemas"]["PlantingData"];
export type PlantingPage = components["schemas"]["PlantingListBody"];
export type PlantingListParams = NonNullable<operations["farming_planting_list"]["parameters"]["query"]>;

export const PLANTING_PICKER_PAGE_SIZE = 100;

export const REMOVED_FIELD_LABEL = "Talhão removido";
export const REMOVED_HARVEST_LABEL = "Safra removida";

export const plantingKeys = {
  all: ["plantings"] as const,
  lists: () => [...plantingKeys.all, "list"] as const,
  list: (params: PlantingListParams, scope?: RecordScope) =>
    [...plantingKeys.lists(), { ...params, ...scopeKey(scope) }] as const,
  details: () => [...plantingKeys.all, "detail"] as const,
  detail: (id: string, scope?: RecordScope) => [...plantingKeys.details(), id, scopeKey(scope)] as const,
};

export async function fetchPlantings(
  params: PlantingListParams,
  { signal, ...scope }: RequestScope = {},
): Promise<PlantingPage> {
  const result = await api.GET("/plantings", {
    params: { query: params, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result);
}

export async function fetchPlanting(id: string, { signal, ...scope }: RequestScope = {}): Promise<Planting> {
  const result = await api.GET("/plantings/{id}", {
    params: { path: { id }, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result).data;
}

export function plantingListQueryOptions(params: PlantingListParams, scope?: RecordScope) {
  return queryOptions({
    queryKey: plantingKeys.list(params, scope),
    queryFn: ({ signal }) => fetchPlantings(params, { ...scope, signal }),
  });
}

export function plantingQueryOptions(id: string, scope?: RecordScope) {
  return queryOptions({
    queryKey: plantingKeys.detail(id, scope),
    queryFn: ({ signal }) => fetchPlanting(id, { ...scope, signal }),
  });
}

export function plantingName(planting: Pick<Planting, "field_name" | "harvest_name">): string {
  return `${planting.field_name ?? "Talhão removido"} · ${planting.harvest_name ?? "Safra removida"}`;
}
