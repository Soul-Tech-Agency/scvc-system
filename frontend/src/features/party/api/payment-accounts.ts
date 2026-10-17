import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { isApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { refreshPermissionsOnForbidden } from "./partners";

export type PaymentAccount = components["schemas"]["PaymentAccountData"];
export type RegisterPaymentAccountBody = components["schemas"]["RegisterPaymentAccountBody"];
export type UpdatePaymentAccountBody = components["schemas"]["UpdatePaymentAccountBody"];

export const PAYMENT_ACCOUNTS_PER_PAGE = 100;

const REFRESHING_CODES: readonly string[] = ["conflict", "primary_payment_account"];

export const paymentAccountKeys = {
  all: ["partner-payment-accounts"] as const,
  lists: () => [...paymentAccountKeys.all, "list"] as const,
  list: (partnerId: string) => [...paymentAccountKeys.lists(), partnerId] as const,
  details: () => [...paymentAccountKeys.all, "detail"] as const,
  detail: (partnerId: string, accountId: string) =>
    [...paymentAccountKeys.details(), partnerId, accountId] as const,
};

export async function fetchPaymentAccounts(
  partnerId: string,
  signal?: AbortSignal,
): Promise<PaymentAccount[]> {
  const result = await api.GET("/partners/{id}/payment-accounts", {
    params: { path: { id: partnerId }, query: { page: 1, per_page: PAYMENT_ACCOUNTS_PER_PAGE } },
    signal,
  });
  return dataOf(result).data;
}

export async function fetchPaymentAccount(
  partnerId: string,
  accountId: string,
  signal?: AbortSignal,
): Promise<PaymentAccount> {
  const result = await api.GET("/partners/{id}/payment-accounts/{account_id}", {
    params: { path: { id: partnerId, account_id: accountId } },
    signal,
  });
  return dataOf(result).data;
}

export async function registerPaymentAccount(
  partnerId: string,
  body: RegisterPaymentAccountBody,
): Promise<PaymentAccount> {
  const result = await api.POST("/partners/{id}/payment-accounts", {
    params: { path: { id: partnerId } },
    body,
  });
  return dataOf(result).data;
}

export async function updatePaymentAccount(
  partnerId: string,
  accountId: string,
  body: UpdatePaymentAccountBody,
): Promise<PaymentAccount> {
  const result = await api.PATCH("/partners/{id}/payment-accounts/{account_id}", {
    params: { path: { id: partnerId, account_id: accountId } },
    body,
  });
  return dataOf(result).data;
}

export async function removePaymentAccount(
  partnerId: string,
  accountId: string,
): Promise<PaymentAccount> {
  const result = await api.DELETE("/partners/{id}/payment-accounts/{account_id}", {
    params: { path: { id: partnerId, account_id: accountId } },
  });
  return dataOf(result).data;
}

export function paymentAccountsQueryOptions(partnerId: string) {
  return queryOptions({
    queryKey: paymentAccountKeys.list(partnerId),
    queryFn: ({ signal }) => fetchPaymentAccounts(partnerId, signal),
  });
}

export function paymentAccountQueryOptions(partnerId: string, accountId: string) {
  return queryOptions({
    queryKey: paymentAccountKeys.detail(partnerId, accountId),
    queryFn: ({ signal }) => fetchPaymentAccount(partnerId, accountId, signal),
  });
}

export function usePaymentAccounts(partnerId: string, enabled = true) {
  return useQuery({ ...paymentAccountsQueryOptions(partnerId), enabled });
}

export function usePaymentAccount(partnerId: string, accountId: string, enabled = true) {
  return useQuery({ ...paymentAccountQueryOptions(partnerId, accountId), enabled });
}

function useRefreshPaymentAccounts(partnerId: string) {
  const queryClient = useQueryClient();
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: paymentAccountKeys.list(partnerId) }),
      queryClient.invalidateQueries({
        queryKey: [...paymentAccountKeys.details(), partnerId],
        refetchType: "none",
      }),
    ]);
}

export function useRegisterPaymentAccount(partnerId: string) {
  const queryClient = useQueryClient();
  const refresh = useRefreshPaymentAccounts(partnerId);
  return useMutation({
    mutationFn: (body: RegisterPaymentAccountBody) => registerPaymentAccount(partnerId, body),
    onSuccess: refresh,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export type UpdatePaymentAccountVariables = {
  accountId: string;
  body: UpdatePaymentAccountBody;
};

export function useUpdatePaymentAccount(partnerId: string) {
  const queryClient = useQueryClient();
  const refresh = useRefreshPaymentAccounts(partnerId);
  return useMutation({
    mutationFn: ({ accountId, body }: UpdatePaymentAccountVariables) =>
      updatePaymentAccount(partnerId, accountId, body),
    onSuccess: async (account) => {
      await refresh();
      queryClient.setQueryData(paymentAccountKeys.detail(partnerId, account.id), account);
    },
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      if (isApiError(error) && (error.status === 404 || REFRESHING_CODES.includes(error.code))) {
        void refresh();
      }
    },
  });
}

export function useRemovePaymentAccount(partnerId: string) {
  const queryClient = useQueryClient();
  const refresh = useRefreshPaymentAccounts(partnerId);
  return useMutation({
    mutationFn: (accountId: string) => removePaymentAccount(partnerId, accountId),
    onSuccess: refresh,
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      if (
        isApiError(error) &&
        (error.status === 404 || REFRESHING_CODES.includes(error.code))
      ) {
        void refresh();
      }
    },
  });
}
