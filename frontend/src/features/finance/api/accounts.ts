import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import {
  financeAccountKeys,
  inCompany,
  removedAccountKeys,
  transactionKeys,
  type AccountListParams,
  type RemovedAccountListParams,
} from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import type { AccountDetailData } from "./correction-contract";
import { REGISTER_TRANSACTION_PATH, refreshAfterMoney } from "./transactions";

export type Account = components["schemas"]["AccountData"];
export type AccountDetail = AccountDetailData;
export type AccountPage = components["schemas"]["AccountListBody"];
export type RemovedAccount = components["schemas"]["RemovedAccountData"];
export type RemovedAccountPage = components["schemas"]["RemovedAccountListBody"];
export type RestoreAccountBody = components["schemas"]["RestoreAccountBody"];
export type RegisterAccountBody = components["schemas"]["RegisterAccountBody"];
export type UpdateAccountBody = components["schemas"]["UpdateAccountBody"];
export type TransferBody = components["schemas"]["TransferBody"];
export type Transfer = components["schemas"]["TransferData"];

export const ACCOUNT_PAGE_SIZE = 100;

export const ALL_ACCOUNTS_PARAMS: AccountListParams = { page: 1, per_page: ACCOUNT_PAGE_SIZE };

export async function fetchAccounts(
  params: AccountListParams,
  signal?: AbortSignal,
  companyId?: string,
): Promise<AccountPage> {
  return dataOf(await api.GET("/accounts", { params: { query: params }, signal, headers: companyHeaders(companyId) }));
}

export async function fetchAccount(id: string, signal?: AbortSignal, companyId?: string): Promise<AccountDetail> {
  return dataOf(
    await api.GET("/accounts/{id}", { params: { path: { id } }, signal, headers: companyHeaders(companyId) }),
  ).data;
}

export async function registerAccount(body: RegisterAccountBody): Promise<Account> {
  return dataOf(await api.POST("/accounts", { body })).data;
}

export async function updateAccount(id: string, body: UpdateAccountBody): Promise<Account> {
  return dataOf(await api.PATCH("/accounts/{id}", { params: { path: { id } }, body })).data;
}

export type RemoveAccountInput = { id: string; confirmClosedMonths?: boolean };

export async function removeAccount({ id, confirmClosedMonths }: RemoveAccountInput): Promise<Account> {
  const query = confirmClosedMonths ? { confirm_closed_months: true } : {};
  return dataOf(await api.DELETE("/accounts/{id}", { params: { path: { id }, query } })).data;
}

export async function fetchRemovedAccounts(
  companyId: string | undefined,
  params: RemovedAccountListParams,
  signal?: AbortSignal,
): Promise<RemovedAccountPage> {
  return dataOf(
    await api.GET("/accounts/removed", { params: { query: params }, signal, headers: companyHeaders(companyId) }),
  );
}

export async function restoreAccount(
  companyId: string | undefined,
  id: string,
  body: RestoreAccountBody,
): Promise<Account> {
  const result = await api.POST("/accounts/{id}/restore", {
    params: { path: { id } },
    body,
    headers: companyHeaders(companyId),
  });
  return dataOf(result).data;
}

export async function transferBetweenAccounts(
  id: string,
  body: TransferBody,
  key: string,
  companyId?: string,
): Promise<{ transfer: Transfer; alreadySaved: boolean }> {
  const result = await api.POST("/accounts/{id}/transfer", {
    params: { path: { id } },
    body,
    headers: { ...companyHeaders(companyId), "Idempotency-Key": key },
  });
  return { transfer: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export function accountListQueryOptions(params: AccountListParams = ALL_ACCOUNTS_PARAMS, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(financeAccountKeys.list(params), companyId),
    queryFn: ({ signal }) => fetchAccounts(params, signal, companyId),
  });
}

export function payableFrom(page: AccountPage | undefined) {
  const rows = (page?.data ?? []).filter((account) => !account.has_bills);
  const count = page ? page.meta.total - (page.data.length - rows.length) : null;
  return { rows, count, only: count === 1 ? (rows[0]?.id ?? null) : null };
}

export function accountQueryOptions(id: string, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(financeAccountKeys.detail(id), companyId),
    queryFn: ({ signal }) => fetchAccount(id, signal, companyId),
  });
}

export function useAccounts(
  params: AccountListParams = ALL_ACCOUNTS_PARAMS,
  { enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {},
) {
  return useQuery({ ...accountListQueryOptions(params, companyId), placeholderData: keepPreviousData, enabled });
}

export function useAccount(id: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...accountQueryOptions(id ?? ""), enabled: enabled && id !== null });
}

export type SavedAccountState = "pending" | "live" | "removed";

export function useSavedAccountState(id: string | null, { enabled = true }: { enabled?: boolean } = {}): SavedAccountState {
  const on = enabled && id !== null;
  const list = useQuery({ ...accountListQueryOptions(), enabled: on });
  const rows = list.data?.data ?? [];
  const listed = rows.some((account) => account.id === id);
  const complete = list.data !== undefined && list.data.meta.total <= rows.length;
  const detail = useQuery({ ...accountQueryOptions(id ?? ""), enabled: on && list.data !== undefined && !listed, retry: false });
  if (!on || listed) return "live";
  if (list.isPending) return "pending";
  if (list.isError) return "live";
  if (detail.data) return detail.data.deleted_at !== null ? "removed" : "live";
  if (detail.isPending) return "pending";
  return complete ? "removed" : "live";
}

export function useRegisterAccount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerAccount,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeAccountKeys.lists() }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateAccount(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateAccountBody) => updateAccount(id, body),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: financeAccountKeys.detail(id) }),
        queryClient.invalidateQueries({ queryKey: financeAccountKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: transactionKeys.lists() }),
      ]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveAccount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeAccount,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: financeAccountKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: removedAccountKeys.all }),
      ]),
  });
}

export function useRemovedAccounts(params: RemovedAccountListParams) {
  const companyId = useActiveCompany()?.company.id;
  return useQuery({
    queryKey: removedAccountKeys.list(companyId, params),
    queryFn: ({ signal }) => fetchRemovedAccounts(companyId, params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useRestoreAccount() {
  const companyId = useActiveCompany()?.company.id;
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, version }: { id: string; version: number }) => restoreAccount(companyId, id, { version }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
        queryClient.invalidateQueries({ queryKey: transactionKeys.lists() }),
      ]),
  });
}

export function useTransfer() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_TRANSACTION_PATH);
  return useMutation({
    mutationFn: ({ from, answerLost, body }: { from: string; answerLost?: boolean; body: TransferBody }) =>
      send(async (key) =>
        refuseUnexpectedRepeat(await transferBetweenAccounts(from, body, key, companyId), answerLost),
      ),
    onSuccess: () => refreshAfterMoney(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterMoney(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}
