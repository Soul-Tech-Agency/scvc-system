import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { harvestClosingKeys } from "./finance-keys";

export type HarvestClosing = components["schemas"]["HarvestClosingData"];
export type HarvestClosingPage = components["schemas"]["HarvestClosingListBody"];

export const HARVEST_CLOSINGS_PATH = "/comercial/fechamentos-de-safra";

const IN_FORCE_PAGE_SIZE = 100;

export function harvestClosingPath(id: string): string {
  return `${HARVEST_CLOSINGS_PATH}/${id}`;
}

export function newHarvestClosingPath(harvestId: string): string {
  return `${HARVEST_CLOSINGS_PATH}/novo?safra=${harvestId}`;
}

export async function fetchHarvestClosings(
  harvestId: string,
  perPage: number,
  signal?: AbortSignal,
): Promise<HarvestClosingPage> {
  return dataOf(
    await api.GET("/harvest-closings", { params: { query: { harvest_id: harvestId, per_page: perPage } }, signal }),
  );
}

export async function fetchClosingsInForce(signal?: AbortSignal): Promise<HarvestClosingPage> {
  const query = { status: "closed", per_page: IN_FORCE_PAGE_SIZE };
  return dataOf(await api.GET("/harvest-closings", { params: { query }, signal }));
}

export function harvestClosingsQueryOptions(harvestId: string, perPage: number) {
  return queryOptions({
    queryKey: harvestClosingKeys.list(harvestId, perPage),
    queryFn: ({ signal }) => fetchHarvestClosings(harvestId, perPage, signal),
    retry: false,
  });
}

export function closingsInForceQueryOptions() {
  return queryOptions({
    queryKey: harvestClosingKeys.inForce(),
    queryFn: ({ signal }) => fetchClosingsInForce(signal),
    retry: false,
  });
}
