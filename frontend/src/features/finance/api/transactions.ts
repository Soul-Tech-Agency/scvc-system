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
import { plantingKeys } from "@/lib/records/plantings";

import type { UpdateTransactionBody, VersionedTransaction } from "./correction-contract";
import { expenseReportKeys } from "./expense-report";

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

export async function fetchTransaction(id: string, signal?: AbortSignal): Promise<VersionedTransaction> {
  return dataOf(await api.GET("/transactions/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateTransaction(id: string, body: UpdateTransactionBody): Promise<VersionedTransaction> {
  return dataOf(await api.PATCH("/transactions/{id}", { params: { path: { id } }, body })).data;
}

export function transactionQueryOptions(id: string) {
  return queryOptions({
    queryKey: transactionKeys.detail(id),
    queryFn: ({ signal }) => fetchTransaction(id, signal),
  });
}

export function useTransaction(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...transactionQueryOptions(id), enabled, retry: false });
}

export function useUpdateTransaction(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateTransactionBody) => updateTransaction(id, body),
    onSuccess: (saved) => {
      queryClient.setQueryData(transactionKeys.detail(id), saved);
      return Promise.all([
        refreshAfterMoney(queryClient),
        queryClient.invalidateQueries({ queryKey: expenseReportKeys.all }),
        queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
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
