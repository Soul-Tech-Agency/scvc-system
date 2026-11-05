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

import {
  categoryReportKeys,
  employeePaymentKeys,
  employeePaymentSummaryKeys,
  employmentKindKeys,
  financeAccountKeys,
  titleKeys,
  transactionKeys,
  type EmployeePaymentListParams,
  type EmployeePaymentSummaryParams,
} from "./keys";

export type PaymentOrigin = "manual" | "scheduled_salary";
// `origin` is not in schema.ts yet (ADR 0015); replace with the generated type after S4.
export type EmployeePayment = components["schemas"]["EmployeePaymentData"] & { origin?: PaymentOrigin };
export type EmployeePaymentPage = Omit<components["schemas"]["EmployeePaymentListBody"], "data"> & { data: EmployeePayment[] };
export type EmployeeMonth = components["schemas"]["EmployeeMonthData"];
export type RegisterEmployeePaymentBody = components["schemas"]["RegisterEmployeePaymentBody"];
export type EmploymentKind = components["schemas"]["EmploymentKindData"];

export async function fetchEmployeePayments(
  params: EmployeePaymentListParams,
  signal?: AbortSignal,
): Promise<EmployeePaymentPage> {
  return dataOf(await api.GET("/employee-payments", { params: { query: params as never }, signal })) as EmployeePaymentPage;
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

export async function registerEmployeePayment(body: RegisterEmployeePaymentBody): Promise<EmployeePayment> {
  return dataOf(await api.POST("/employee-payments", { body })).data;
}

export async function cancelEmployeePayment(id: string): Promise<EmployeePayment> {
  return dataOf(await api.POST("/employee-payments/{id}/cancel", { params: { path: { id } } })).data;
}

export async function fetchEmploymentKind(partnerId: string, signal?: AbortSignal): Promise<EmploymentKind | null> {
  const page = dataOf(
    await api.GET("/employees", { params: { query: { partner_id: partnerId, status: "all" } }, signal }),
  );
  const latest = [...page.data].sort((a, b) => b.created_at.localeCompare(a.created_at))[0];
  return latest?.kind ?? null;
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

/** AC-14: true when the system already launched a salary for this employee and month. */
export function useScheduledSalaryLaunched(employeeId: string | null, month: string | null) {
  const params: EmployeePaymentListParams | null =
    employeeId && month && /^\d{4}-\d{2}$/.test(month)
      ? {
          employee_id: employeeId,
          kind: "salary",
          status: "registered",
          from_month: month,
          to_month: month,
          origin: "scheduled_salary",
          per_page: 1,
        }
      : null;
  return useQuery({
    queryKey: [...employeePaymentKeys.all, "scheduled-salary", employeeId, month] as const,
    queryFn: ({ signal }) => fetchEmployeePayments(params as EmployeePaymentListParams, signal),
    enabled: params !== null,
    retry: false,
    select: (page) => page.data.length > 0,
  });
}

function refreshAfterChange(queryClient: ReturnType<typeof useQueryClient>) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: employeePaymentKeys.all }),
    queryClient.invalidateQueries({ queryKey: employeePaymentSummaryKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
    queryClient.invalidateQueries({ queryKey: transactionKeys.all }),
    queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
  ]);
}

export function useRegisterEmployeePayment() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerEmployeePayment,
    onSuccess: (payment) => {
      queryClient.setQueryData(employeePaymentKeys.detail(payment.id), payment);
      return refreshAfterChange(queryClient);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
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
