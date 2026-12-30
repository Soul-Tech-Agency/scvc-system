import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { harvestClosingKeys } from "./finance-keys";

export type HarvestClosing = components["schemas"]["HarvestClosingData"];
export type HarvestClosingPage = components["schemas"]["HarvestClosingListBody"];

export const HARVEST_CLOSINGS_PATH = "/comercial/fechamentos-de-safra";

export const OUTDATED_CLOSING = {
  label: "Desatualizado",
  title: "O estoque da safra mudou depois do fechamento.",
};

const IN_FORCE_PAGE_SIZE = 100;
const MAX_IN_FORCE_PAGES = 50;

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

export async function fetchHarvestClosingPage(
  page: number,
  perPage: number,
  signal?: AbortSignal,
): Promise<HarvestClosingPage> {
  return dataOf(await api.GET("/harvest-closings", { params: { query: { page, per_page: perPage } }, signal }));
}

export async function fetchClosingsInForce(signal?: AbortSignal): Promise<HarvestClosing[]> {
  const all: HarvestClosing[] = [];
  for (let page = 1; page <= MAX_IN_FORCE_PAGES; page += 1) {
    const query = { status: "closed", page, per_page: IN_FORCE_PAGE_SIZE };
    const result = dataOf(await api.GET("/harvest-closings", { params: { query }, signal }));
    all.push(...result.data);
    if (result.data.length === 0 || all.length >= result.meta.total) break;
  }
  return all;
}

export function harvestClosingsQueryOptions(harvestId: string, perPage: number) {
  return queryOptions({
    queryKey: harvestClosingKeys.list(harvestId, perPage),
    queryFn: ({ signal }) => fetchHarvestClosings(harvestId, perPage, signal),
    retry: false,
  });
}

export function harvestClosingPageQueryOptions(page: number, perPage: number) {
  return queryOptions({
    queryKey: harvestClosingKeys.page(page, perPage),
    queryFn: ({ signal }) => fetchHarvestClosingPage(page, perPage, signal),
  });
}

export function closingsInForceQueryOptions() {
  return queryOptions({
    queryKey: harvestClosingKeys.inForce(),
    queryFn: ({ signal }) => fetchClosingsInForce(signal),
    retry: false,
  });
}
