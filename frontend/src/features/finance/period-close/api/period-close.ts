import { useMutation, useQueries, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { FINANCE_SCOPE, financeAccountKeys } from "@/features/finance/api/keys";
import { fetchTransactions, refreshAfterMoney, type TransactionPage } from "@/features/finance/api/transactions";
import { useCan } from "@/lib/account/active-company-context";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { getActiveCompanyId } from "@/lib/active-company";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, useRegisterKeys } from "@/lib/api/register-key";
import { singleUpload, uploadWithProgress } from "@/lib/api/upload";
import { monthEnd } from "@/lib/month";
import { CHANGED_MONTHS_KEY } from "@/lib/records/changed-months";

import { lineCannotBePosted } from "../lib/errors";
import {
  forcedPreviewOf,
  previewFunrural,
  type ForcedPreview,
  type FunruralPreview,
  type RecomputePlan,
  type RecomputeTarget,
} from "../lib/funrural";
import { lastClosedMonth, nextMonthToClose, oldestMonth } from "../lib/months";
import { periodCloseKeys } from "./keys";
import type {
  AccountPeriodClose,
  CloseAccountBody,
  CloseSettingsAccount,
  CloseSettingsBody,
  MonthDetail,
  MonthSummary,
  BillToClose,
  PostStatementLineBody,
  Reconciliation,
  ReopenedMonths,
  StatementUploadResult,
} from "./types";

export const MOVEMENTS_PAGE_SIZE = 50;
export const STATEMENT_FILE_NAME = "extrato.ofx";
const OLDEST_YEAR = 2000;

type AccountMonth = { accountId: string; month: string };

export async function fetchCloseMonths(year: number, signal?: AbortSignal): Promise<MonthSummary[]> {
  return dataOf(await api.GET("/period-closes/months", { params: { query: { year } }, signal })).data;
}

export async function fetchCloseMonth(month: string, signal?: AbortSignal): Promise<MonthDetail> {
  return dataOf(
    await api.GET("/period-closes/months/{month}", { params: { path: { month } }, signal }),
  ).data;
}

export async function fetchReconciliation(
  { accountId, month }: AccountMonth,
  signal?: AbortSignal,
): Promise<Reconciliation> {
  return dataOf(
    await api.GET("/accounts/{id}/reconciliations/{month}", {
      params: { path: { id: accountId, month } },
      signal,
    }),
  ).data;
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

export type CloseProgress = { lastClosed: string | null; nextToClose: string | null };

export async function fetchCloseProgress(fromYear: number, signal?: AbortSignal): Promise<CloseProgress> {
  let firstMonth: string | null = null;
  for (let year = fromYear; year >= OLDEST_YEAR; year -= 1) {
    const rows = await fetchCloseMonths(year, signal);
    if (rows.length === 0) break;
    const closed = lastClosedMonth(rows);
    if (closed) return { lastClosed: closed, nextToClose: nextMonthToClose(closed, null) };
    firstMonth = oldestMonth(rows);
  }
  return { lastClosed: null, nextToClose: nextMonthToClose(null, firstMonth) };
}

export async function uploadStatement({
  accountId,
  month,
  file,
}: AccountMonth & { file: File }): Promise<StatementUploadResult> {
  return singleUpload(
    uploadWithProgress<StatementUploadResult>(
      `/accounts/${encodeURIComponent(accountId)}/statements/${encodeURIComponent(month)}`,
      file,
      { fileName: STATEMENT_FILE_NAME },
    ),
  );
}

export async function setStatementBalance({
  accountId,
  month,
  balanceCents,
}: AccountMonth & { balanceCents: number }): Promise<Reconciliation | null> {
  return dataOf(
    await api.PUT("/accounts/{id}/statements/{month}/balance", {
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
}: AccountMonth & { lineIds: string[]; transactionIds: string[] }): Promise<Reconciliation | null> {
  return dataOf(
    await api.POST("/accounts/{id}/reconciliations/{month}/matches", {
      params: { path: { id: accountId, month } },
      body: { line_ids: lineIds, transaction_ids: transactionIds },
    }),
  ).data;
}

export const POST_LINE_PATH = "/accounts/{id}/reconciliations/{month}/lines/{line_id}/transaction";

export async function postStatementLine(
  { accountId, month, lineId, body }: AccountMonth & { lineId: string; body: PostStatementLineBody },
  key: string,
  companyId?: string,
): Promise<{ data: Reconciliation | null; alreadySaved: boolean }> {
  const result = await api.POST(POST_LINE_PATH, {
    params: { path: { id: accountId, month, line_id: lineId } },
    body,
    headers: { ...companyHeaders(companyId), "Idempotency-Key": key },
  });
  return { data: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function removeMatch({
  accountId,
  month,
  matchId,
}: AccountMonth & { matchId: string }): Promise<Reconciliation | null> {
  return dataOf(
    await api.DELETE("/accounts/{id}/reconciliations/{month}/matches/{match_id}", {
      params: { path: { id: accountId, month, match_id: matchId } },
    }),
  ).data;
}

export async function fetchBillToClose({ accountId, month }: AccountMonth, signal?: AbortSignal): Promise<BillToClose> {
  return dataOf(
    await api.GET("/accounts/{id}/bill-to-close/{month}", { params: { path: { id: accountId, month } }, signal }),
  ).data;
}

export async function closeAccount(
  { accountId, ...body }: CloseAccountBody & { accountId: string },
  companyId?: string,
): Promise<AccountPeriodClose> {
  return dataOf(
    await api.POST("/accounts/{id}/period-closes", {
      params: { path: { id: accountId } },
      body,
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export async function reopenAccount(
  { accountId, month, reason }: AccountMonth & { reason: string },
  companyId?: string,
): Promise<ReopenedMonths> {
  return dataOf(
    await api.POST("/accounts/{id}/period-closes/{month}/reopen", {
      params: { path: { id: accountId, month } },
      body: { reason },
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export async function closeMonth(month: string, companyId?: string): Promise<MonthDetail | null> {
  return dataOf(
    await api.POST("/period-closes/months/{month}/close", {
      params: { path: { month } },
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export async function reopenMonth(
  { month, reason }: { month: string; reason: string },
  companyId?: string,
): Promise<MonthDetail | null> {
  return dataOf(
    await api.POST("/period-closes/months/{month}/reopen", {
      params: { path: { month } },
      body: { reason },
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export async function saveCloseSettings({
  accountId,
  ...body
}: CloseSettingsBody & { accountId: string }): Promise<CloseSettingsAccount> {
  return dataOf(
    await api.PATCH("/accounts/{id}/close-settings", { params: { path: { id: accountId } }, body }),
  ).data;
}

export function useCloseMonths(year: number, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.monthsOfYear(year),
    queryFn: ({ signal }) => fetchCloseMonths(year, signal),
    enabled,
  });
}

export function useClosedMonths(months: readonly string[]): (month: string) => boolean | undefined {
  const canRead = useCan("account:read");
  const years = canRead ? [...new Set(months.map((month) => Number(month.slice(0, 4))))] : [];
  const reads = useQueries({
    queries: years.map((year) => ({
      queryKey: periodCloseKeys.monthsOfYear(year),
      queryFn: ({ signal }: { signal: AbortSignal }) => fetchCloseMonths(year, signal),
    })),
  });
  return (month) =>
    reads[years.indexOf(Number(month.slice(0, 4)))]?.data?.some(
      (row) => row.month === month.slice(0, 7) && row.state === "closed",
    );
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

export function useBillToClose(accountId: string, month: string) {
  return useQuery({
    queryKey: periodCloseKeys.billToClose(accountId, month),
    queryFn: ({ signal }) => fetchBillToClose({ accountId, month }, signal),
  });
}

export function useMonthMovements(accountId: string, month: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: periodCloseKeys.movements(accountId, month),
    queryFn: ({ signal }) => fetchMonthMovements({ accountId, month }, signal),
    enabled,
  });
}

export function useCloseProgress(fromYear: number) {
  return useQuery({
    queryKey: periodCloseKeys.lastClosed(fromYear),
    queryFn: ({ signal }) => fetchCloseProgress(fromYear, signal),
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
    queryClient.invalidateQueries({ queryKey: CHANGED_MONTHS_KEY }),
  ]);
}

async function showReconciliation(
  queryClient: QueryClient,
  { accountId, month }: AccountMonth,
  data: Reconciliation | null,
) {
  const key = periodCloseKeys.reconciliation(accountId, month);
  if (!data) {
    return Promise.all([queryClient.invalidateQueries({ queryKey: key }), refreshSummaries(queryClient, month)]);
  }
  await queryClient.cancelQueries({ queryKey: key });
  queryClient.setQueryData(key, data);
  return refreshSummaries(queryClient, month);
}

function useReconciliationWrite<TInput extends AccountMonth>(write: (input: TInput) => Promise<Reconciliation | null>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: write,
    onSuccess: (data, input) => showReconciliation(queryClient, input, data),
  });
}

export function useSetStatementBalance() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: setStatementBalance,
    onSuccess: (data, { accountId, month }) => {
      if (!data) return;
      queryClient.setQueryData(periodCloseKeys.reconciliation(accountId, month), data);
      return refreshSummaries(queryClient, month);
    },
  });
}

export function useCreateMatch() {
  return useReconciliationWrite(createMatch);
}

export function useRemoveMatch() {
  return useReconciliationWrite(removeMatch);
}

export function usePostStatementLine() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(POST_LINE_PATH);
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: (input: Parameters<typeof postStatementLine>[0]) => {
      const { companyId, send } = keyOf(input.lineId);
      return send((key) => postStatementLine(input, key, companyId));
    },
    onSuccess: ({ data }, input) =>
      Promise.all([showReconciliation(queryClient, input, data), refreshAfterMoney(queryClient)]),
    onError: (error, input) => {
      if (lineCannotBePosted(error)) return showReconciliation(queryClient, input, null);
      if (mayHaveBeenSaved(error)) {
        void showReconciliation(queryClient, input, null);
        void refreshAfterMoney(queryClient);
      }
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUploadStatement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: uploadStatement,
    onSuccess: (result, { accountId, month }) => {
      const key = periodCloseKeys.reconciliation(accountId, month);
      if (result.data) {
        queryClient.setQueryData(key, result.data);
        return refreshSummaries(queryClient, month);
      }
      return Promise.all([queryClient.invalidateQueries({ queryKey: key }), refreshSummaries(queryClient, month)]);
    },
  });
}

export function useCloseAccount(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: (input: Parameters<typeof closeAccount>[0]) => closeAccount(input, companyId),
    onSuccess: () => refreshEverything(queryClient),
  });
}

export function useReopenAccount(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: (input: Parameters<typeof reopenAccount>[0]) => reopenAccount(input, companyId),
    onSuccess: () => refreshEverything(queryClient),
  });
}

function useMonthWrite<TInput>(
  write: (input: TInput) => Promise<MonthDetail | null>,
  monthOf: (input: TInput) => string,
  companyId?: string,
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: write,
    onSuccess: async (data, input) => {
      const key = periodCloseKeys.month(monthOf(input));
      const shown = data && (!companyId || companyId === getActiveCompanyId());
      if (shown) {
        await queryClient.cancelQueries({ queryKey: key });
        queryClient.setQueryData(key, data);
      }
      return Promise.all([
        shown ? null : queryClient.invalidateQueries({ queryKey: key }),
        queryClient.invalidateQueries({ queryKey: periodCloseKeys.months() }),
        queryClient.invalidateQueries({ queryKey: periodCloseKeys.reconciliations() }),
        queryClient.invalidateQueries({ queryKey: periodCloseKeys.lastClosedAll() }),
        queryClient.invalidateQueries({ queryKey: CHANGED_MONTHS_KEY }),
      ]);
    },
  });
}

export function useCloseMonthAction(companyId?: string) {
  return useMonthWrite((month: string) => closeMonth(month, companyId), (month) => month, companyId);
}

export function useReopenMonth(companyId?: string) {
  return useMonthWrite(
    (input: Parameters<typeof reopenMonth>[0]) => reopenMonth(input, companyId),
    ({ month }) => month,
    companyId,
  );
}

async function recomputeFunrural(
  body: {
    mode: "dry_run" | "apply";
    purchase_ids?: string[];
    plan_digest?: string;
    force?: true;
    note?: string;
  },
  companyId?: string,
): Promise<RecomputePlan> {
  return dataOf(
    await api.POST("/purchase-withholdings/recompute-competence", { body, headers: companyHeaders(companyId) }),
  ).data;
}

export type FunruralSimulation = FunruralPreview & { companyId?: string };
export type ForcedSimulation = ForcedPreview & { companyId?: string };

export function useSimulateFunrural() {
  return useMutation({
    mutationFn: async (target: RecomputeTarget): Promise<FunruralSimulation> => {
      const companyId = getActiveCompanyId() ?? undefined;
      const preview = await previewFunrural(target, (purchaseIds) =>
        recomputeFunrural({ mode: "dry_run", purchase_ids: purchaseIds }, companyId),
      );
      return { ...preview, companyId };
    },
  });
}

export function useSimulateForcedFunrural() {
  return useMutation({
    mutationFn: async ({
      purchaseIds,
      companyId,
      note,
    }: Pick<ForcedSimulation, "purchaseIds" | "companyId" | "note">): Promise<ForcedSimulation> => {
      const plan = await recomputeFunrural(
        { mode: "dry_run", purchase_ids: purchaseIds, force: true, note },
        companyId,
      );
      return { ...forcedPreviewOf(purchaseIds, note, plan), companyId };
    },
  });
}

export function useApplyFunrural() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: periodCloseKeys.writes(),
    mutationFn: async (simulation: FunruralSimulation | ForcedSimulation) => {
      const { purchaseIds, planDigest, companyId } = simulation;
      if (planDigest === null || purchaseIds.length === 0) return null;
      const forced = "note" in simulation ? { force: true as const, note: simulation.note } : {};
      return recomputeFunrural(
        { mode: "apply", purchase_ids: purchaseIds, plan_digest: planDigest, ...forced },
        companyId,
      );
    },
    onSettled: (_plan, error) => {
      const reading = queryClient.invalidateQueries({ queryKey: [FINANCE_SCOPE] });
      return error ? undefined : reading;
    },
  });
}

export function useSaveCloseSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: saveCloseSettings,
    onSuccess: () => refreshEverything(queryClient),
  });
}
