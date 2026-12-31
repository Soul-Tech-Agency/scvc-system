import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { plantingCostKeys } from "@/lib/records/farming-keys";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import {
  movementKeys,
  reverseManualMovement,
  type ManualReverseInput,
  type Movement,
  type MovementListParams,
  type NegativeBalance,
} from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { refreshWaitingLoads } from "@/lib/records/waiting-loads";

import { harvestCostKeys } from "./harvests";

export const REGISTER_MOVEMENT_PATH = "/movements";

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

export async function registerMovement(
  body: RegisterMovementBody,
  key: string,
  companyId?: string,
): Promise<{ movement: Movement; negativeBalances: NegativeBalance[]; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_MOVEMENT_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  const { data, negative_balances } = dataOf(result);
  return { movement: data, negativeBalances: negative_balances, alreadySaved: result.response.status === 200 };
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

function refreshAfterRegister(queryClient: QueryClient) {
  refreshWaitingLoads(queryClient);
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: movementKeys.lists() }),
    queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
    queryClient.invalidateQueries({ queryKey: harvestCostKeys.all }),
    queryClient.invalidateQueries({ queryKey: harvestClosingKeys.all }),
  ]);
}

export function useRegisterMovement() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_MOVEMENT_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterMovementBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerMovement(body, key, companyId), answerLost)),
    onSuccess: () => refreshAfterRegister(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterRegister(queryClient);
    },
  });
}

export function useReverseManualMovement(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ManualReverseInput) => reverseManualMovement(id, input),
    onSuccess: () => {
      refreshWaitingLoads(queryClient);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: movementKeys.all }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestCostKeys.all }),
        queryClient.invalidateQueries({ queryKey: plantingCostKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestClosingKeys.all }),
      ]);
    },
  });
}
