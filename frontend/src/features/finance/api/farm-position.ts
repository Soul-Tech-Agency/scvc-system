import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { farmPositionKeys } from "./keys";

export type FarmHarvestComparison = components["schemas"]["HarvestComparisonData"];
export type FarmSaleContract = components["schemas"]["ContractData"];
export type GrainMerchantBalances = components["schemas"]["GrainMerchantBalancesData"];
export type GrainMerchantBalance = components["schemas"]["GrainMerchantBalanceData"];

const CONTRACTS_PAGE_SIZE = 100;
const MAX_CONTRACT_PAGES = 50;

export async function fetchFarmProduction(harvestId: string, signal?: AbortSignal): Promise<FarmHarvestComparison> {
  return dataOf(await api.GET("/farming/reports/harvest", { params: { query: { harvest_id: harvestId } }, signal }))
    .data;
}

export async function fetchFarmSaleContracts(harvestId: string, signal?: AbortSignal): Promise<FarmSaleContract[]> {
  const all: FarmSaleContract[] = [];
  for (let page = 1; page <= MAX_CONTRACT_PAGES; page += 1) {
    const result = dataOf(
      await api.GET("/contracts", {
        params: { query: { kind: "sale", harvest_id: harvestId, page, per_page: CONTRACTS_PAGE_SIZE } },
        signal,
      }),
    );
    all.push(...result.data);
    if (result.data.length === 0 || all.length >= result.meta.total) break;
  }
  const seen = new Set<string>();
  return all.filter((contract) => (seen.has(contract.id) ? false : (seen.add(contract.id), true)));
}

export async function fetchGrainMerchantBalances(
  harvestId: string,
  signal?: AbortSignal,
): Promise<GrainMerchantBalances> {
  return dataOf(
    await api.GET("/stock-balances/at-grain-merchants", { params: { query: { harvest_id: harvestId } }, signal }),
  ).data;
}

export function useGrainMerchantBalances(harvestId: string | null, enabled: boolean) {
  return useQuery({
    queryKey: farmPositionKeys.merchantBalances(harvestId ?? ""),
    queryFn: ({ signal }) => fetchGrainMerchantBalances(harvestId ?? "", signal),
    enabled: enabled && harvestId !== null,
  });
}

export function useFarmProduction(harvestId: string | null, enabled: boolean) {
  return useQuery({
    queryKey: farmPositionKeys.production(harvestId ?? ""),
    queryFn: ({ signal }) => fetchFarmProduction(harvestId ?? "", signal),
    enabled: enabled && harvestId !== null,
    placeholderData: keepPreviousData,
  });
}

export function useFarmSaleContracts(harvestId: string | null, enabled: boolean) {
  return useQuery({
    queryKey: farmPositionKeys.contracts(harvestId ?? ""),
    queryFn: ({ signal }) => fetchFarmSaleContracts(harvestId ?? "", signal),
    enabled: enabled && harvestId !== null,
    placeholderData: keepPreviousData,
  });
}
