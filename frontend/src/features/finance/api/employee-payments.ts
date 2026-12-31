import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { isYearMonth } from "@/lib/month";

import { staysOnSalary } from "../lib/employee-payments";
import {
  advanceSplitKeys,
  cardBillKeys,
  cardKeys,
  carriedAdvancesKeys,
  employeePaymentKeys,
  employeePaymentSummaryKeys,
  employmentKindKeys,
  financeAccountKeys,
  titleKeys,
  transactionKeys,
  type EmployeePaymentListParams,
  type EmployeePaymentSummaryParams,
} from "./keys";

export type EmployeePayment = components["schemas"]["EmployeePaymentData"];
export type EmployeePaymentPage = components["schemas"]["EmployeePaymentListBody"];
export type EmployeeMonth = components["schemas"]["EmployeeMonthData"];
export type RegisterEmployeePaymentBody = components["schemas"]["RegisterEmployeePaymentBody"];
export type RegisteredEmployeePayment = components["schemas"]["RegisteredEmployeePaymentBody"];
export type SalaryDuplicate = components["schemas"]["SalaryDuplicateData"];
export type SalaryLine = components["schemas"]["SalaryLineData"];
export type RepeatingLine = components["schemas"]["RepeatingLineData"];
export type RepeatingSalaryLines = components["schemas"]["RepeatingSalaryLinesData"];
export type SetRepeatingSalaryLinesBody = components["schemas"]["SetRepeatingSalaryLinesBody"];
export type SetSalaryLinesBody = components["schemas"]["SetSalaryLinesBody"];
export type EmploymentKind = components["schemas"]["EmploymentKindData"];
type Employee = components["schemas"]["EmployeeData"];
export type AdvanceCarry = components["schemas"]["AdvanceCarryData"];
export type AdvanceSplit = components["schemas"]["AdvanceSplitData"];

export async function fetchEmployeePayments(
  params: EmployeePaymentListParams,
  signal?: AbortSignal,
): Promise<EmployeePaymentPage> {
  return dataOf(await api.GET("/employee-payments", { params: { query: params }, signal }));
}

export async function fetchEmployeePayment(id: string, signal?: AbortSignal): Promise<EmployeePayment> {
  return dataOf(await api.GET("/employee-payments/{id}", { params: { path: { id } }, signal })).data;
}

export async function fetchEmployeePaymentSummary(
  params: EmployeePaymentSummaryParams,
  signal?: AbortSignal,
): Promise<EmployeeMonth[]> {
  return dataOf(await api.GET("/employee-payments/summary", { params: { query: params }, signal })).data;
}

export const REGISTER_EMPLOYEE_PAYMENT_PATH = "/employee-payments";

export async function registerEmployeePayment(
  body: RegisterEmployeePaymentBody,
  key: string,
  companyId?: string,
): Promise<RegisteredEmployeePayment & { alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_EMPLOYEE_PAYMENT_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { ...dataOf(result), alreadySaved: result.response.status === 200 };
}

export async function cancelEmployeePayment(id: string): Promise<EmployeePayment> {
  return dataOf(await api.POST("/employee-payments/{id}/cancel", { params: { path: { id } } })).data;
}

export async function deductEmployeeAdvances(id: string): Promise<EmployeePayment> {
  return dataOf(await api.POST("/employee-payments/{id}/deduct-advances", { params: { path: { id } } })).data;
}

export async function setSalaryLines(id: string, body: SetSalaryLinesBody): Promise<EmployeePayment> {
  return dataOf(await api.PUT("/employee-payments/{id}/salary-lines", { params: { path: { id } }, body })).data;
}

export async function fetchRepeatingSalaryLines(employeeId: string, signal?: AbortSignal): Promise<RepeatingSalaryLines> {
  return dataOf(
    await api.GET("/repeating-salary-lines/{employee_id}", { params: { path: { employee_id: employeeId } }, signal }),
  ).data;
}

export async function setRepeatingSalaryLines(
  employeeId: string,
  body: SetRepeatingSalaryLinesBody,
): Promise<RepeatingSalaryLines> {
  return dataOf(
    await api.PUT("/repeating-salary-lines/{employee_id}", { params: { path: { employee_id: employeeId } }, body }),
  ).data;
}

const SALARIES_PER_PAGE = 100;

export async function fetchMonthSalaries(month: string, signal?: AbortSignal): Promise<EmployeePayment[]> {
  const salaries: EmployeePayment[] = [];
  for (let page = 1; ; page += 1) {
    const { data, meta } = await fetchEmployeePayments(
      { kind: "salary", status: "registered", from_month: month, to_month: month, page, per_page: SALARIES_PER_PAGE },
      signal,
    );
    salaries.push(...data);
    if (data.length === 0 || page * SALARIES_PER_PAGE >= meta.total) return salaries;
  }
}

async function fetchLatestEmployee(partnerId: string, signal?: AbortSignal): Promise<Employee | null> {
  const page = dataOf(
    await api.GET("/employees", { params: { query: { partner_id: partnerId, status: "all" } }, signal }),
  );
  return [...page.data].sort((a, b) => b.created_at.localeCompare(a.created_at))[0] ?? null;
}

export async function fetchEmploymentKind(partnerId: string, signal?: AbortSignal): Promise<EmploymentKind | null> {
  return (await fetchLatestEmployee(partnerId, signal))?.kind ?? null;
}

export async function mayBePartOfNextLaunch(
  { employeeId, month, amount }: { employeeId: string; month: string; amount: number },
  { canReadEmployees }: { canReadEmployees: boolean },
): Promise<boolean> {
  const { meta } = await fetchEmployeePayments({
    employee_id: employeeId,
    kind: "salary",
    status: "registered",
    from_month: month,
    to_month: month,
    per_page: 1,
  });
  if (meta.total > 0) return false;
  if (!canReadEmployees) return true;
  const employee = await fetchLatestEmployee(employeeId);
  return (
    employee?.status === "active" &&
    employee.salary !== null &&
    amount < employee.salary &&
    (employee.salary_starts_month === null || employee.salary_starts_month <= month)
  );
}

export function employeePaymentQueryOptions(id: string) {
  return queryOptions({
    queryKey: employeePaymentKeys.detail(id),
    queryFn: ({ signal }) => fetchEmployeePayment(id, signal),
  });
}

export function useEmployeePayments(params: EmployeePaymentListParams) {
  return useQuery({
    queryKey: employeePaymentKeys.list(params),
    queryFn: ({ signal }) => fetchEmployeePayments(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useEmployeePayment(id: string) {
  return useQuery(employeePaymentQueryOptions(id));
}

export function useMonthSalaries(month: string | null) {
  return useQuery({
    queryKey: [...employeePaymentKeys.all, "month-salaries", month] as const,
    queryFn: ({ signal }) => fetchMonthSalaries(month ?? "", signal),
    enabled: month !== null,
    staleTime: 0,
  });
}

export function useEmployeePaymentSummary(params: EmployeePaymentSummaryParams) {
  return useQuery({
    queryKey: employeePaymentSummaryKeys.summary(params),
    queryFn: ({ signal }) => fetchEmployeePaymentSummary(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useEmploymentKind(partnerId: string | null, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: employmentKindKeys.detail(partnerId ?? ""),
    queryFn: ({ signal }) => fetchEmploymentKind(partnerId ?? "", signal),
    enabled: enabled && partnerId !== null,
    retry: false,
  });
}

export type ScheduledSalaryOutcome = "canceled" | "warning" | null;

export function scheduledSalaryOutcome(items: readonly Pick<EmployeePayment, "amount" | "open_amount">[]): ScheduledSalaryOutcome {
  if (items.length === 0) return null;
  return items.some((item) => item.open_amount === null || item.open_amount >= item.amount) ? "canceled" : "warning";
}

export type OpenSalary = { title_id: string; amount: number; open_amount: number; installments: number | null };

export function openSalaryOf(items: readonly EmployeePayment[]): OpenSalary | null {
  const open = items.flatMap(({ title_id, amount, open_amount, title_installments_count: installments }) =>
    title_id && open_amount ? [{ title_id, amount, open_amount, installments }] : [],
  );
  return open.length === 1 ? open[0] : null;
}

export function isPartlyPaid({ amount, open_amount }: OpenSalary): boolean {
  return open_amount < amount;
}

export function mayBePart(salary: OpenSalary | null | undefined, amount: number): boolean {
  return salary != null && amount <= salary.open_amount && amount < salary.amount;
}

export function scheduledSalaryQueryOptions(employeeId: string, month: string) {
  return queryOptions({
    queryKey: [...employeePaymentKeys.all, "scheduled-salary", employeeId, month] as const,
    queryFn: ({ signal }) =>
      fetchEmployeePayments(
        {
          employee_id: employeeId,
          kind: "salary",
          status: "registered",
          from_month: month,
          to_month: month,
          origin: "scheduled_salary",
          per_page: 50,
        },
        signal,
      ),
    retry: false,
    networkMode: "always",
  });
}

function useScheduledSalary<T>(
  employeeId: string | null,
  month: string | null,
  enabled: boolean,
  select: (page: EmployeePaymentPage) => T,
) {
  return useQuery({
    ...scheduledSalaryQueryOptions(employeeId ?? "", month ?? ""),
    enabled: enabled && Boolean(employeeId) && isYearMonth(month),
    select,
  });
}

export function useScheduledSalaryLaunched(employeeId: string | null, month: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useScheduledSalary(employeeId, month, enabled, (page) => scheduledSalaryOutcome(page.data));
}

export function useOpenScheduledSalary(employeeId: string | null, month: string | null, { enabled }: { enabled: boolean }) {
  return useScheduledSalary(employeeId, month, enabled, (page) => openSalaryOf(page.data));
}

const TYPING_PAUSE_MS = 400;

export function useAdvanceSplit(
  employeeId: string | null,
  month: string | null,
  amount: number | null,
  { enabled }: { enabled: boolean },
) {
  return useQuery({
    queryKey: advanceSplitKeys.split(employeeId, month, amount),
    queryFn: async ({ signal }) => {
      await new Promise((resolve) => setTimeout(resolve, TYPING_PAUSE_MS));
      signal.throwIfAborted();
      const query = { employee_id: employeeId ?? "", reference_month: month ?? "", amount: amount ?? 0 };
      return dataOf(await api.GET("/employee-payments/advance-split", { params: { query }, signal })).data;
    },
    enabled: enabled && Boolean(employeeId) && isYearMonth(month) && amount !== null && amount > 0,
    placeholderData: keepPreviousData,
    staleTime: 0,
    retry: false,
    networkMode: "always",
  });
}

const ADVANCES_READ = 100;

function useCarriedAdvances(
  employeeId: string | null,
  month: string | null,
  enabled: boolean,
  select: (page: EmployeePaymentPage) => number,
): number | undefined {
  const { data, isFetching, isError } = useQuery({
    queryKey: carriedAdvancesKeys.until(employeeId, month),
    queryFn: ({ signal }) =>
      fetchEmployeePayments(
        {
          employee_id: employeeId ?? "",
          kind: "advance",
          status: "registered",
          to_month: month ?? "",
          per_page: ADVANCES_READ,
        },
        signal,
      ),
    enabled: enabled && Boolean(employeeId) && isYearMonth(month),
    staleTime: 0,
    retry: false,
    networkMode: "always",
    select,
  });
  return isFetching || isError ? undefined : data;
}

function waitingAdvances({ meta }: EmployeePaymentPage): number {
  return meta.totals.waiting_advances ?? 0;
}

export function useWaitingAdvances(employeeId: string, month: string, { enabled }: { enabled: boolean }) {
  return useCarriedAdvances(employeeId, month, enabled, waitingAdvances);
}

export function useAdvancesStoppedBySalary(
  employeeId: string | null,
  month: string | null,
  { enabled }: { enabled: boolean },
) {
  return useCarriedAdvances(employeeId, month, enabled, (page) =>
    page.data
      .flatMap(({ advance_carry: carry }) => (carry && !carry.stopped_by_month ? carry.deductions : []))
      .filter((deduction) => deduction.month === month && !staysOnSalary(deduction))
      .reduce((total, deduction) => total + deduction.amount, waitingAdvances(page)),
  );
}

export function useAdvancesBeforeLaunch(employeeId: string, month: string, { enabled }: { enabled: boolean }) {
  return useCarriedAdvances(employeeId, month, enabled, (page) =>
    page.data
      .filter((each) => !each.advance_carry && each.reference_month === month && each.deducted_amount === null)
      .reduce((total, each) => total + each.amount, waitingAdvances(page)),
  );
}

function refreshAfterChange(queryClient: ReturnType<typeof useQueryClient>) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: employeePaymentKeys.all }),
    queryClient.invalidateQueries({ queryKey: employeePaymentSummaryKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: transactionKeys.all }),
    queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
    queryClient.invalidateQueries({ queryKey: cardKeys.all }),
    queryClient.invalidateQueries({ queryKey: cardBillKeys.all }),
  ]);
}

export function useRegisterEmployeePayment() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_EMPLOYEE_PAYMENT_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterEmployeePaymentBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerEmployeePayment(body, key, companyId), answerLost)),
    onSuccess: ({ data: payment, alreadySaved }) => {
      if (!alreadySaved) queryClient.setQueryData(employeePaymentKeys.detail(payment.id), payment);
      return refreshAfterChange(queryClient);
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterChange(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useDeductEmployeeAdvances() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: deductEmployeeAdvances,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterChange(queryClient),
  });
}

export function useRepeatingSalaryLines(employeeId: string) {
  return useQuery({
    queryKey: [...employeePaymentKeys.all, "repeating-salary-lines", employeeId] as const,
    queryFn: ({ signal }) => fetchRepeatingSalaryLines(employeeId, signal),
    staleTime: Infinity,
    gcTime: 0,
  });
}

export function useSetRepeatingSalaryLines(employeeId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: SetRepeatingSalaryLinesBody) => setRepeatingSalaryLines(employeeId, body),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterChange(queryClient),
  });
}

export function useSetSalaryLines(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: SetSalaryLinesBody) => setSalaryLines(id, body),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterChange(queryClient),
  });
}

export function useCancelEmployeePayment() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: cancelEmployeePayment,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterChange(queryClient),
  });
}
