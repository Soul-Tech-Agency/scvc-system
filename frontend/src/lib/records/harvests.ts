import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "./scope";

export type Harvest = components["schemas"]["HarvestData"];
export type HarvestPage = components["schemas"]["HarvestListBody"];
export type HarvestListParams = NonNullable<
  operations["inventory_harvest_list"]["parameters"]["query"]
>;

export const harvestKeys = {
  all: ["harvests"] as const,
  lists: () => [...harvestKeys.all, "list"] as const,
  list: (params: HarvestListParams, scope?: RecordScope) =>
    [...harvestKeys.lists(), { ...params, ...scopeKey(scope) }] as const,
  details: () => [...harvestKeys.all, "detail"] as const,
  detail: (id: string, scope?: RecordScope) =>
    [...harvestKeys.details(), id, scopeKey(scope)] as const,
};

export async function fetchHarvests(
  params: HarvestListParams,
  { signal, ...scope }: RequestScope = {},
): Promise<HarvestPage> {
  const result = await api.GET("/harvests", {
    params: { query: params, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result);
}

export async function fetchHarvest(
  id: string,
  { signal, ...scope }: RequestScope = {},
): Promise<Harvest> {
  const result = await api.GET("/harvests/{id}", {
    params: { path: { id }, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result).data;
}

export function harvestListQueryOptions(params: HarvestListParams, scope?: RecordScope) {
  return queryOptions({
    queryKey: harvestKeys.list(params, scope),
    queryFn: ({ signal }) => fetchHarvests(params, { ...scope, signal }),
  });
}

export function harvestQueryOptions(id: string, scope?: RecordScope) {
  return queryOptions({
    queryKey: harvestKeys.detail(id, scope),
    queryFn: ({ signal }) => fetchHarvest(id, { ...scope, signal }),
  });
}

const SEASON_LABELS: Readonly<Record<string, string>> = {
  first: "1ª safra (verão)",
  second: "2ª safra (safrinha)",
  third: "3ª safra (inverno)",
};

export function seasonLabel(season: string | null): string | null {
  return season && Object.hasOwn(SEASON_LABELS, season) ? (SEASON_LABELS[season] ?? null) : null;
}

export function harvestText(name: string, word: "safra" | "Safra" = "safra"): string {
  return /^safra\b/i.test(name) ? name : `${word} ${name}`;
}
