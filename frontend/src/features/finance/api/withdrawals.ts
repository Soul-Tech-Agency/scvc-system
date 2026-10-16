import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { categoryReportKeys, titleKeys, withdrawalKeys, type WithdrawalListParams } from "./keys";

export type Withdrawal = components["schemas"]["WithdrawalData"];
export type WithdrawalPage = components["schemas"]["WithdrawalListBody"];
export type UpdateWithdrawalBody = components["schemas"]["UpdateWithdrawalBody"];

export async function fetchWithdrawals(params: WithdrawalListParams, signal?: AbortSignal): Promise<WithdrawalPage> {
  return dataOf(await api.GET("/withdrawals", { params: { query: params }, signal }));
}

export async function fetchWithdrawal(id: string, signal?: AbortSignal): Promise<Withdrawal> {
  return dataOf(await api.GET("/withdrawals/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateWithdrawal(id: string, body: UpdateWithdrawalBody): Promise<Withdrawal> {
  return dataOf(await api.PATCH("/withdrawals/{id}", { params: { path: { id } }, body })).data;
}

export async function cancelWithdrawal(id: string): Promise<Withdrawal> {
  return dataOf(await api.POST("/withdrawals/{id}/cancel", { params: { path: { id } } })).data;
}

export function withdrawalListQueryOptions(params: WithdrawalListParams) {
  return queryOptions({
    queryKey: withdrawalKeys.list(params),
    queryFn: ({ signal }) => fetchWithdrawals(params, signal),
  });
}

export function withdrawalQueryOptions(id: string) {
  return queryOptions({
    queryKey: withdrawalKeys.detail(id),
    queryFn: ({ signal }) => fetchWithdrawal(id, signal),
  });
}

export function useWithdrawals(params: WithdrawalListParams) {
  return useQuery({ ...withdrawalListQueryOptions(params), placeholderData: keepPreviousData });
}

function refreshAfterWithdrawal(queryClient: ReturnType<typeof useQueryClient>) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: withdrawalKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
  ]);
}

export function useUpdateWithdrawal(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateWithdrawalBody) => updateWithdrawal(id, body),
    onSuccess: () => refreshAfterWithdrawal(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useCancelWithdrawal() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: cancelWithdrawal,
    onSuccess: () => refreshAfterWithdrawal(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
