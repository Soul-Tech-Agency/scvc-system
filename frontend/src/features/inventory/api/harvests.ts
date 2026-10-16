import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import {
  harvestKeys,
  harvestListQueryOptions,
  harvestQueryOptions,
  type Harvest,
  type HarvestListParams,
} from "@/lib/records/harvests";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

export type RegisterHarvestBody = components["schemas"]["RegisterHarvestBody"];
export type UpdateHarvestBody = components["schemas"]["UpdateHarvestBody"];
export type HarvestCosts = components["schemas"]["HarvestCostsData"];
export type HarvestCostItem = components["schemas"]["HarvestCostItemData"];

export const harvestCostKeys = {
  all: [...harvestKeys.all, "costs"] as const,
  detail: (id: string) => [...harvestKeys.all, "costs", id] as const,
};

export async function registerHarvest(body: RegisterHarvestBody): Promise<Harvest> {
  return dataOf(await api.POST("/harvests", { body })).data;
}

export async function updateHarvest(id: string, body: UpdateHarvestBody): Promise<Harvest> {
  return dataOf(await api.PATCH("/harvests/{id}", { params: { path: { id } }, body })).data;
}

export async function removeHarvest(id: string): Promise<Harvest> {
  return dataOf(await api.DELETE("/harvests/{id}", { params: { path: { id } } })).data;
}

export async function fetchHarvestCosts(id: string, signal?: AbortSignal): Promise<HarvestCosts> {
  const result = await api.GET("/harvests/{id}/costs", { params: { path: { id } }, signal });
  return dataOf(result).data;
}

export function harvestCostsQueryOptions(id: string) {
  return queryOptions({
    queryKey: harvestCostKeys.detail(id),
    queryFn: ({ signal }) => fetchHarvestCosts(id, signal),
  });
}

export function useHarvests(params: HarvestListParams) {
  return useQuery({ ...harvestListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useHarvest(id: string | null, { enabled = true } = {}) {
  return useQuery({ ...harvestQueryOptions(id ?? ""), enabled: enabled && id !== null });
}

export function useHarvestCosts(id: string) {
  return useQuery(harvestCostsQueryOptions(id));
}

export function useRegisterHarvest() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerHarvest,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: harvestKeys.lists() }),
  });
}

export function useUpdateHarvest(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateHarvestBody) => updateHarvest(id, body),
    onSuccess: (harvest) => {
      queryClient.setQueryData(harvestKeys.detail(id), harvest);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: harvestKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
      ]);
    },
  });
}

export function useRemoveHarvest() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeHarvest,
    onSettled: () => queryClient.invalidateQueries({ queryKey: harvestKeys.lists() }),
  });
}
