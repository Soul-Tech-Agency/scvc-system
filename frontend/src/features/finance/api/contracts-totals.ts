import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { contractsTotalsKeys, type ContractsTotalsParams } from "./keys";

export type ContractsTotals = components["schemas"]["ContractsTotalsBody"];
export type TotalsGroup = components["schemas"]["TotalsGroupData"];
export type TotalsProduct = components["schemas"]["TotalsProductData"];
export type TotalsSide = components["schemas"]["TotalsSideData"];
export type TotalsFigure = components["schemas"]["TotalsFigureData"];
export type TotalsSituation = components["schemas"]["TotalsSituationData"];
export type TotalsBasis = components["schemas"]["TotalsBasisData"];

export async function fetchContractsTotals(
  params: ContractsTotalsParams,
  signal?: AbortSignal,
): Promise<ContractsTotals> {
  return dataOf(await api.GET("/finance/reports/contracts-totals", { params: { query: params }, signal }));
}

export function contractsTotalsQueryOptions(params: ContractsTotalsParams) {
  return queryOptions({
    queryKey: contractsTotalsKeys.list(params),
    queryFn: ({ signal }) => fetchContractsTotals(params, signal),
  });
}

export function useContractsTotals(params: ContractsTotalsParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    ...contractsTotalsQueryOptions(params),
    enabled,
    placeholderData: keepPreviousData,
    refetchOnWindowFocus: true,
    retry: false,
  });
}
