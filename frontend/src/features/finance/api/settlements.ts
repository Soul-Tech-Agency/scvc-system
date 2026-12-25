import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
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
import type { UpdateSettlementBody } from "./correction-contract";
import { documentKeys } from "../documents/api/keys";

export type Settlement = components["schemas"]["SettlementData"];
export type RegisterSettlementBody = components["schemas"]["RegisterSettlementBody"];

export async function registerSettlement({
  companyId,
  ...body
}: RegisterSettlementBody & { companyId?: string }): Promise<Settlement> {
  return dataOf(await api.POST("/settlements", { body, headers: companyHeaders(companyId) })).data;
}

export async function removeSettlement(id: string, companyId?: string): Promise<Settlement> {
  return dataOf(
    await api.DELETE("/settlements/{id}", { params: { path: { id } }, headers: companyHeaders(companyId) }),
  ).data;
}

export async function updateSettlement(id: string, body: UpdateSettlementBody): Promise<Settlement> {
  return dataOf(await api.PATCH("/settlements/{id}", { params: { path: { id } }, body })).data;
}

export function useUpdateSettlement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateSettlementBody }) => updateSettlement(id, body),
    onSuccess: () =>
      Promise.all([
        refreshAfterSettlement(queryClient),
        queryClient.invalidateQueries({ queryKey: documentKeys.all }),
      ]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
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

export function useRemoveSettlement(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => removeSettlement(id, companyId),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterSettlement(queryClient),
  });
}
