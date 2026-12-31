import { useInfiniteQuery, useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { contractKeys, linkableTransactionKeys } from "./keys";
import { refreshAfterMoney } from "./transactions";

export type ContractAdvances = components["schemas"]["ContractAdvancesData"];
export type ContractAdvance = components["schemas"]["ContractAdvanceData"];
export type ContractAdvanceMove = components["schemas"]["ContractAdvanceMoveData"];
export type AdvanceReversal = components["schemas"]["AdvanceReversalData"];
export type SavedContractAdvance = components["schemas"]["SavedContractAdvanceData"];
export type RegisterContractAdvanceBody = components["schemas"]["RegisterContractAdvanceBody"];
export type LinkContractAdvanceBody = components["schemas"]["LinkContractAdvanceBody"];
export type LinkableTransaction = components["schemas"]["LinkableTransactionData"];

export const REGISTER_ADVANCE_PATH = "/contracts/{id}/advances";
export const LINK_ADVANCE_PATH = "/contracts/{id}/advances/link";

export async function registerContractAdvance(
  contractId: string,
  body: RegisterContractAdvanceBody,
  key: string,
  companyId?: string,
): Promise<{ advance: SavedContractAdvance; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_ADVANCE_PATH, {
    params: { path: { id: contractId }, header: { "Idempotency-Key": key } },
    body,
    headers: companyHeaders(companyId),
  });
  return { advance: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function linkContractAdvance(
  contractId: string,
  body: LinkContractAdvanceBody,
  key: string,
  companyId?: string,
): Promise<{ advance: SavedContractAdvance; alreadySaved: boolean }> {
  const result = await api.POST(LINK_ADVANCE_PATH, {
    params: { path: { id: contractId }, header: { "Idempotency-Key": key } },
    body,
    headers: companyHeaders(companyId),
  });
  return { advance: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function reverseContractAdvance({
  id,
  reason,
}: {
  id: string;
  reason: string;
}): Promise<SavedContractAdvance> {
  const params = { path: { id } };
  return dataOf(await api.POST("/contract-advances/{id}/reverse", { params, body: { reason } })).data;
}

function refreshAdvances(queryClient: QueryClient) {
  return Promise.all([queryClient.invalidateQueries({ queryKey: contractKeys.all }), refreshAfterMoney(queryClient)]);
}

export function useRegisterContractAdvance() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(REGISTER_ADVANCE_PATH);
  return useMutation({
    mutationFn: ({
      contractId,
      answerLost,
      ...body
    }: RegisterContractAdvanceBody & { contractId: string; answerLost?: boolean }) => {
      const { companyId, send } = keyOf(contractId);
      return send(async (key) =>
        refuseUnexpectedRepeat(await registerContractAdvance(contractId, body, key, companyId), answerLost),
      );
    },
    onSuccess: () => refreshAdvances(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAdvances(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useLinkableTransactions(contractId: string, search: string) {
  return useInfiniteQuery({
    queryKey: linkableTransactionKeys.of(contractId, search),
    queryFn: async ({ signal, pageParam }) =>
      dataOf(
        await api.GET("/contracts/{id}/advances/linkable-transactions", {
          params: { path: { id: contractId }, query: { page: pageParam, ...(search ? { search } : {}) } },
          signal,
        }),
      ),
    initialPageParam: 1,
    getNextPageParam: ({ meta }) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
    staleTime: 0,
    gcTime: 0,
    retry: false,
  });
}

export function useLinkContractAdvance() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(LINK_ADVANCE_PATH);
  return useMutation({
    mutationFn: ({
      contractId,
      answerLost,
      ...body
    }: LinkContractAdvanceBody & { contractId: string; answerLost?: boolean }) => {
      const { companyId, send } = keyOf(contractId);
      return send(async (key) =>
        refuseUnexpectedRepeat(await linkContractAdvance(contractId, body, key, companyId), answerLost),
      );
    },
    onSuccess: () => refreshAdvances(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAdvances(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useReverseContractAdvance() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: reverseContractAdvance,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAdvances(queryClient),
  });
}
