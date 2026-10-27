import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import {
  commissionKeys,
  contractKeys,
  financeAccountKeys,
  inputPurchaseKeys,
  settlementKeys,
  transactionKeys,
} from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { refreshTitleQueries } from "./titles";

export type Settlement = components["schemas"]["SettlementData"];
export type RegisterSettlementBody = components["schemas"]["RegisterSettlementBody"];

export async function registerSettlement(body: RegisterSettlementBody): Promise<Settlement> {
  return dataOf(await api.POST("/settlements", { body })).data;
}

export async function removeSettlement(id: string): Promise<Settlement> {
  return dataOf(await api.DELETE("/settlements/{id}", { params: { path: { id } } })).data;
}

export function refreshAfterSettlement(queryClient: QueryClient) {
  return Promise.all([
    refreshTitleQueries(queryClient),
    queryClient.invalidateQueries({ queryKey: settlementKeys.all }),
    queryClient.invalidateQueries({ queryKey: transactionKeys.all }),
    queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
    queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.all }),
  ]);
}

export function useRegisterSettlement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerSettlement,
    onSuccess: () => refreshAfterSettlement(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveSettlement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeSettlement,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterSettlement(queryClient),
  });
}
