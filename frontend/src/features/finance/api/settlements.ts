import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isLostAnswer, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import {
  cardBillKeys,
  cardKeys,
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
export type Reversal = components["schemas"]["RemoveSettlementBody"] & { id: string };

export const REGISTER_SETTLEMENT_PATH = "/settlements";

export async function registerSettlement(
  body: RegisterSettlementBody,
  key: string,
  companyId?: string,
): Promise<{ settlement: Settlement; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_SETTLEMENT_PATH, {
    body,
    headers: { ...companyHeaders(companyId), "Idempotency-Key": key },
  });
  return { settlement: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function removeSettlement({ id, reason }: Reversal, companyId?: string): Promise<Settlement> {
  return dataOf(
    await api.DELETE("/settlements/{id}", {
      params: { path: { id } },
      body: { reason },
      headers: companyHeaders(companyId),
    }),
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
    queryClient.invalidateQueries({ queryKey: cardKeys.all }),
    queryClient.invalidateQueries({ queryKey: cardBillKeys.all }),
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
    queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.all }),
  ]);
}

export function useRegisterSettlement() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(REGISTER_SETTLEMENT_PATH);
  return useMutation({
    mutationFn: ({
      companyId,
      answerLost,
      ...body
    }: RegisterSettlementBody & { companyId?: string; answerLost?: boolean }) => {
      const key = keyOf(body.title_id, companyId);
      return key.send(async (value) =>
        refuseUnexpectedRepeat(await registerSettlement(body, value, key.companyId), answerLost),
      );
    },
    onSuccess: () => refreshAfterSettlement(queryClient),
    onError: (error) => {
      if (isLostAnswer(error)) void refreshAfterSettlement(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useRemoveSettlement(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (reversal: Reversal) => removeSettlement(reversal, companyId),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterSettlement(queryClient),
  });
}
