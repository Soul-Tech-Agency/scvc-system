import { useMutation, useQueries, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { financeAccountKeys } from "@/features/finance/api/keys";
import { fetchTransactions, type TransactionPage } from "@/features/finance/api/transactions";
import { API_BASE_URL, api, createApiClient, dataOf } from "@/lib/api/client";
import { uploadWithProgress } from "@/lib/api/upload";
import { monthEnd } from "@/lib/month";

import { periodCloseKeys } from "./keys";
import type { PeriodClosePaths } from "./paths";
import type {
  AccountPeriodClose,
  CloseAccountBody,
  CloseSettingsAccount,
  CloseSettingsBody,
  MonthDetail,
  MonthSummary,
  Reconciliation,
  ReopenedMonths,
  StatementUploadResult,
} from "./types";

export const MOVEMENTS_PAGE_SIZE = 50;
export const STATEMENT_FILE_NAME = "extrato.ofx";
const MEMBERS_PAGE_SIZE = 100;

const periodCloseApi = createApiClient<PeriodClosePaths>(API_BASE_URL);

type AccountMonth = { accountId: string; month: string };

export async function fetchCloseMonths(year: number, signal?: AbortSignal): Promise<MonthSummary[]> {
  return dataOf(await periodCloseApi.GET("/period-closes/months", { params: { query: { year } }, signal })).data;
}

export async function fetchCloseMonth(month: string, signal?: AbortSignal): Promise<MonthDetail> {
  return dataOf(
    await periodCloseApi.GET("/period-closes/months/{month}", { params: { path: { month } }, signal }),
  ).data;
}

export async function fetchReconciliation(
  { accountId, month }: AccountMonth,
  signal?: AbortSignal,
): Promise<Reconciliation> {
  return dataOf(
    await periodCloseApi.GET("/accounts/{id}/reconciliations/{month}", {
      params: { path: { id: accountId, month } },
      signal,
    }),
  ).data;
}

export async function fetchCloseSettingsAccount(accountId: string, signal?: AbortSignal): Promise<CloseSettingsAccount> {
  return dataOf(await periodCloseApi.GET("/accounts/{id}", { params: { path: { id: accountId } }, signal })).data;
}

export async function fetchMonthMovements(
  { accountId, month }: AccountMonth,
  signal?: AbortSignal,
): Promise<TransactionPage> {
  return fetchTransactions(
    { account_id: accountId, from: `${month}-01`, to: monthEnd(month), page: 1, per_page: MOVEMENTS_PAGE_SIZE },
    signal,
  );
}

export async function fetchOwnerCount(signal?: AbortSignal): Promise<number> {
  const members = dataOf(
    await api.GET("/members", { params: { query: { page: 1, per_page: MEMBERS_PAGE_SIZE } }, signal }),
  ).data;
  return members.filter((member) => member.role === "owner").length;
}

export async function uploadStatement({
  accountId,
  month,
  file,
}: AccountMonth & { file: File }): Promise<StatementUploadResult> {
  return uploadWithProgress<StatementUploadResult>(
    `/accounts/${encodeURIComponent(accountId)}/statements/${encodeURIComponent(month)}`,
    file,
    { fileName: STATEMENT_FILE_NAME },
  );
}

export async function setStatementBalance({
  accountId,
  month,
  balanceCents,
}: AccountMonth & { balanceCents: number }): Promise<Reconciliation> {
  return dataOf(
    await periodCloseApi.PUT("/accounts/{id}/statements/{month}/balance", {
      params: { path: { id: accountId, month } },
      body: { balance_cents: balanceCents },
    }),
  ).data;
}

export async function createMatch({
  accountId,
  month,
  lineIds,
  transactionIds,
}: AccountMonth & { lineIds: string[]; transactionIds: string[] }): Promise<Reconciliation> {
  return dataOf(
    await periodCloseApi.POST("/accounts/{id}/reconciliations/{month}/matches", {
      params: { path: { id: accountId, month } },
      body: { line_ids: lineIds, transaction_ids: transactionIds },
    }),
  ).data;
}

export async function removeMatch({ accountId, month, matchId }: AccountMonth & { matchId: string }): Promise<Reconciliation> {
  return dataOf(
    await periodCloseApi.DELETE("/accounts/{id}/reconciliations/{month}/matches/{match_id}", {
      params: { path: { id: accountId, month, match_id: matchId } },
    }),
  ).data;
}

export async function closeAccount({ accountId, ...body }: CloseAccountBody & { accountId: string }): Promise<AccountPeriodClose> {
  return dataOf(
    await periodCloseApi.POST("/accounts/{id}/period-closes", { params: { path: { id: accountId } }, body }),
  ).data;
}

export async function reopenAccount({ accountId, month, reason }: AccountMonth & { reason: string }): Promise<ReopenedMonths> {
  return dataOf(
    await periodCloseApi.POST("/accounts/{id}/period-closes/{month}/reopen", {
      params: { path: { id: accountId, month } },
      body: { reason },
    }),
  ).data;
}

export async function closeMonth(month: string): Promise<MonthDetail> {
  return dataOf(await periodCloseApi.POST("/period-closes/months/{month}/close", { params: { path: { month } } })).data;
}

export async function reopenMonth({ month, reason }: { month: string; reason: string }): Promise<MonthDetail> {
  return dataOf(
    await periodCloseApi.POST("/period-closes/months/{month}/reopen", { params: { path: { month } }, body: { reason } }),
  ).data;
}

export async function saveCloseSettings({
  accountId,
  ...body
}: CloseSettingsBody & { accountId: string }): Promise<CloseSettingsAccount> {
  return dataOf(
    await periodCloseApi.PATCH("/accounts/{id}/close-settings", { params: { path: { id: accountId } }, body }),
  ).data;
}

export function useCloseMonths(year: number, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.monthsOfYear(year),
    queryFn: ({ signal }) => fetchCloseMonths(year, signal),
    enabled,
  });
}

export function useCloseMonth(month: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.month(month),
    queryFn: ({ signal }) => fetchCloseMonth(month, signal),
    enabled,
    retry: false,
  });
}

export function useReconciliation(accountId: string, month: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.reconciliation(accountId, month),
    queryFn: ({ signal }) => fetchReconciliation({ accountId, month }, signal),
    enabled,
    retry: false,
    refetchOnWindowFocus: true,
  });
}

export function yearsBetween(from: string, to: string): number[] {
  const first = Number(from.slice(0, 4));
  const last = Number(to.slice(0, 4));
  const years: number[] = [];
  for (let year = first; year <= last; year += 1) years.push(year);
  return years;
}

export function useClosedCompanyMonths(from: string, to: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQueries({
    queries: yearsBetween(from, to).map((year) => ({
      queryKey: periodCloseKeys.monthsOfYear(year),
      queryFn: ({ signal }: { signal: AbortSignal }) => fetchCloseMonths(year, signal),
      enabled,
    })),
    combine: (results) =>
      new Set(
        results.flatMap((result) =>
          (result.data ?? []).filter((row) => row.state === "closed").map((row) => row.month),
        ),
      ),
  });
}

export function useMonthMovements(accountId: string, month: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.movements(accountId, month),
    queryFn: ({ signal }) => fetchMonthMovements({ accountId, month }, signal),
    enabled,
  });
}

export function useCloseSettingsAccount(accountId: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.account(accountId),
    queryFn: ({ signal }) => fetchCloseSettingsAccount(accountId, signal),
    enabled,
  });
}

export function useOwnerCount({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.owners(),
    queryFn: ({ signal }) => fetchOwnerCount(signal),
    enabled,
  });
}

function refreshSummaries(queryClient: QueryClient, month: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: periodCloseKeys.months() }),
    queryClient.invalidateQueries({ queryKey: periodCloseKeys.month(month) }),
  ]);
}

function refreshEverything(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: periodCloseKeys.all }),
    queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
  ]);
}

function useReconciliationWrite<TInput extends AccountMonth>(write: (input: TInput) => Promise<Reconciliation>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: write,
    onSuccess: (data, { accountId, month }) => {
      queryClient.setQueryData(periodCloseKeys.reconciliation(accountId, month), data);
      return refreshSummaries(queryClient, month);
    },
  });
}

export function useSetStatementBalance() {
  return useReconciliationWrite(setStatementBalance);
}

export function useCreateMatch() {
  return useReconciliationWrite(createMatch);
}

export function useRemoveMatch() {
  return useReconciliationWrite(removeMatch);
}

export function useUploadStatement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: uploadStatement,
    onSuccess: (result, { accountId, month }) => {
      const key = periodCloseKeys.reconciliation(accountId, month);
      if (result.data) {
        queryClient.setQueryData(periodCloseKeys.uploadOutcome(accountId, month), result);
        queryClient.setQueryData(key, result.data);
      } else void queryClient.invalidateQueries({ queryKey: key });
      return refreshSummaries(queryClient, month);
    },
  });
}

export function useCloseAccount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: closeAccount,
    onSuccess: () => refreshEverything(queryClient),
  });
}

export function useReopenAccount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: reopenAccount,
    onSuccess: () => refreshEverything(queryClient),
  });
}

function useMonthWrite<TInput>(write: (input: TInput) => Promise<MonthDetail>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: write,
    onSuccess: (data) => {
      queryClient.setQueryData(periodCloseKeys.month(data.month), data);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: periodCloseKeys.months() }),
        queryClient.invalidateQueries({ queryKey: periodCloseKeys.reconciliations() }),
      ]);
    },
  });
}

export function useCloseMonthAction() {
  return useMonthWrite(closeMonth);
}

export function useReopenMonth() {
  return useMonthWrite(reopenMonth);
}

export function useSaveCloseSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: saveCloseSettings,
    onSuccess: (account) => {
      queryClient.setQueryData(periodCloseKeys.account(account.id), account);
      return refreshEverything(queryClient);
    },
  });
}
