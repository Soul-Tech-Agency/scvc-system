import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { plantingCostKeys } from "@/lib/records/farming-keys";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import {
  movementKeys,
  reverseManualMovement,
  type ManualReverseInput,
  type Movement,
  type MovementListParams,
} from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

import { harvestCostKeys } from "./harvests";

export type RegisterMovementBody = components["schemas"]["RegisterMovementBody"];
export type MovementPage = components["schemas"]["MovementListBody"];

export async function fetchMovements(
  params: MovementListParams,
  signal?: AbortSignal,
): Promise<MovementPage> {
  return dataOf(await api.GET("/movements", { params: { query: params }, signal }));
}

export async function fetchMovement(id: string, signal?: AbortSignal): Promise<Movement> {
  const result = await api.GET("/movements/{id}", { params: { path: { id } }, signal });
  return dataOf(result).data;
}

export async function registerMovement(body: RegisterMovementBody): Promise<Movement> {
  return dataOf(await api.POST("/movements", { body })).data;
}

export function movementListQueryOptions(params: MovementListParams) {
  return queryOptions({
    queryKey: movementKeys.list(params),
    queryFn: ({ signal }) => fetchMovements(params, signal),
  });
}

export function movementQueryOptions(id: string) {
  return queryOptions({
    queryKey: movementKeys.detail(id),
    queryFn: ({ signal }) => fetchMovement(id, signal),
  });
}

export function useMovements(params: MovementListParams, { enabled = true } = {}) {
  return useQuery({
    ...movementListQueryOptions(params),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useMovement(id: string) {
  return useQuery(movementQueryOptions(id));
}

export function useRegisterMovement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerMovement,
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: movementKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestCostKeys.all }),
      ]),
  });
}

export function useReverseManualMovement(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ManualReverseInput) => reverseManualMovement(id, input),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: movementKeys.all }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestCostKeys.all }),
        queryClient.invalidateQueries({ queryKey: plantingCostKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestClosingKeys.previews() }),
      ]),
  });
}
