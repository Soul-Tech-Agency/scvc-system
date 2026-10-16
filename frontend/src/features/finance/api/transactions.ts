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
  categoryReportKeys,
  financeAccountKeys,
  transactionKeys,
  type TransactionListParams,
} from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type Transaction = components["schemas"]["TransactionData"];
export type TransactionPage = components["schemas"]["TransactionListBody"];
export type RegisterTransactionBody = components["schemas"]["RegisterTransactionBody"];

export async function fetchTransactions(
  params: TransactionListParams,
  signal?: AbortSignal,
): Promise<TransactionPage> {
  return dataOf(await api.GET("/transactions", { params: { query: params }, signal }));
}

export async function registerTransaction(body: RegisterTransactionBody): Promise<Transaction> {
  return dataOf(await api.POST("/transactions", { body })).data;
}

export async function removeTransaction(id: string): Promise<Transaction> {
  return dataOf(await api.DELETE("/transactions/{id}", { params: { path: { id } } })).data;
}

export function transactionListQueryOptions(params: TransactionListParams) {
  return queryOptions({
    queryKey: transactionKeys.list(params),
    queryFn: ({ signal }) => fetchTransactions(params, signal),
  });
}

export function useTransactions(
  params: TransactionListParams,
  { enabled = true }: { enabled?: boolean } = {},
) {
  return useQuery({
    ...transactionListQueryOptions(params),
    placeholderData: keepPreviousData,
    enabled,
  });
}

function refreshAfterMoney(queryClient: ReturnType<typeof useQueryClient>) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: transactionKeys.all }),
    queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
    queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
  ]);
}

export function useRegisterTransaction() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerTransaction,
    onSuccess: () => refreshAfterMoney(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveTransaction() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeTransaction,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterMoney(queryClient),
  });
}
