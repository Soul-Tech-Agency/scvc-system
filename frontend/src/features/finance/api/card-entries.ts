import { useMutation, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isLostAnswer, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { financeKeys } from "./keys";

export type CardEntry = components["schemas"]["CardEntryData"];
type SavedEntry = { entry: CardEntry; alreadySaved: boolean };

export const CARD_CHARGE_PATH = "/cards/{id}/charges";
export const CARD_REFUND_PATH = "/cards/{id}/refunds";
export const CARRY_CARD_BILL_PATH = "/card-bills/{id}/carry";

type Bodies = {
  [CARD_CHARGE_PATH]: components["schemas"]["RegisterCardChargeBody"];
  [CARD_REFUND_PATH]: components["schemas"]["RegisterCardRefundBody"];
  [CARRY_CARD_BILL_PATH]: components["schemas"]["CarryCardBillBody"];
};

type EntryRequest<TBody> = {
  id: string;
  keyForm: string;
  companyId?: string;
  answerLost: boolean;
  body: TBody;
};

function useRegisterEntry<TPath extends keyof Bodies>(
  path: TPath,
  send: (id: string, body: Bodies[TPath], headers: { "Idempotency-Key": string }) => Promise<SavedEntry>,
) {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(path);
  return useMutation({
    mutationFn: ({ id, keyForm, companyId, answerLost, body }: EntryRequest<Bodies[TPath]>) => {
      const key = keyOf(keyForm, companyId);
      return key.send(async (value) =>
        refuseUnexpectedRepeat(
          await send(id, body, { ...companyHeaders(key.companyId), "Idempotency-Key": value }),
          answerLost,
        ),
      );
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
    onError: (error) => {
      if (isLostAnswer(error)) void queryClient.invalidateQueries({ queryKey: financeKeys.all });
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useRegisterCharge() {
  return useRegisterEntry(CARD_CHARGE_PATH, async (id, body, headers) => {
    const result = await api.POST(CARD_CHARGE_PATH, { params: { path: { id }, header: headers }, body, headers });
    const status: number = result.response.status;
    return { entry: dataOf(result).data, alreadySaved: status === 200 };
  });
}

export function useRegisterRefund() {
  return useRegisterEntry(CARD_REFUND_PATH, async (id, body, headers) => {
    const result = await api.POST(CARD_REFUND_PATH, { params: { path: { id }, header: headers }, body, headers });
    const status: number = result.response.status;
    return { entry: dataOf(result).data, alreadySaved: status === 200 };
  });
}

export function useCarryCardBill() {
  return useRegisterEntry(CARRY_CARD_BILL_PATH, async (id, body, headers) => {
    const result = await api.POST(CARRY_CARD_BILL_PATH, { params: { path: { id } }, body, headers });
    const status: number = result.response.status;
    return { entry: dataOf(result).data, alreadySaved: status === 200 };
  });
}

export function useMoveCardEntry(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, shift }: { id: string; shift: number }) =>
      dataOf(
        await api.POST("/card-entries/{id}/move", {
          params: { path: { id } },
          body: { shift },
          headers: companyHeaders(companyId),
        }),
      ).data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
  });
}

export function useReverseCardEntry(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      await api.DELETE("/card-entries/{id}", { params: { path: { id } }, headers: companyHeaders(companyId) });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
  });
}
