import { keepPreviousData, queryOptions, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError, isApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { EMPLOYEE_PAYMENTS_PER_PAGE, fetchEmployeePayments } from "@/lib/records/employee-payments";

import { PREVIEW_FAILED_CODE, PREVIEW_FAILED_TEXT, UNANSWERED_CODE, previousMonthQuestion } from "../lib/previous-month";
import { salaryKeys } from "./keys";

export type SalaryPreviewParams = NonNullable<operations["staff_employee_salary_preview"]["parameters"]["query"]>;

export type SalaryPreview = components["schemas"]["SalaryPreviewData"];

export type SalaryLaunch = components["schemas"]["SalaryLaunchData"];

export type SalaryStop = components["schemas"]["SalaryStopData"];

export const SALARY_LAUNCHES_PAGE_SIZE = 12;

export async function fetchSalaryPreview(params: SalaryPreviewParams, companyId?: string, signal?: AbortSignal) {
  return dataOf(
    await api.GET("/employees/salary-preview", { params: { query: params }, signal, headers: companyHeaders(companyId) }),
  ).data;
}

export async function fetchSalaryLaunches(id: string, signal?: AbortSignal) {
  return dataOf(
    await api.GET("/employees/{id}/salary-launches", {
      params: { path: { id }, query: { page: 1, per_page: SALARY_LAUNCHES_PAGE_SIZE } },
      signal,
    }),
  );
}

function salaryPreviewOptions(params: SalaryPreviewParams | null, companyId?: string) {
  return queryOptions({
    queryKey: salaryKeys.preview(params),
    queryFn: ({ signal }) => fetchSalaryPreview(params as SalaryPreviewParams, companyId, signal),
    retry: false,
    staleTime: 60_000,
  });
}

export function useSalaryPreview(params: SalaryPreviewParams | null, companyId?: string) {
  return useQuery({
    ...salaryPreviewOptions(params, companyId),
    enabled: params !== null,
    placeholderData: params === null ? undefined : keepPreviousData,
  });
}

export function usePreviousMonthCheck(companyId?: string) {
  const queryClient = useQueryClient();
  return async (params: SalaryPreviewParams, shown: SalaryPreview | undefined): Promise<boolean> => {
    let fresh: SalaryPreview;
    try {
      fresh = await queryClient.fetchQuery({ ...salaryPreviewOptions(params, companyId), staleTime: 0, networkMode: "always" });
    } catch (error) {
      if (isApiError(error) && error.status >= 400 && error.status < 500) throw error;
      throw new ApiError({ status: 0, code: PREVIEW_FAILED_CODE, message: `${PREVIEW_FAILED_TEXT} Este envio não salvou nada.` });
    }
    const month = fresh.previous_month;
    if (!month) return false;
    const asked = shown?.previous_month;
    if (asked?.reference_month !== month.reference_month || asked.since_reference_month !== month.since_reference_month) {
      throw new ApiError({
        status: 422,
        code: UNANSWERED_CODE,
        message: `Antes de salvar, responda: ${previousMonthQuestion(month)}`,
      });
    }
    return true;
  };
}

export function useSalaryLaunches(id: string, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: salaryKeys.launches(id),
    queryFn: ({ signal }) => fetchSalaryLaunches(id, signal),
    enabled,
    staleTime: 0,
  });
}

export function useEmployeePayments(partnerId: string, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: salaryKeys.payments(partnerId),
    queryFn: ({ signal }) => fetchEmployeePayments({ employee_id: partnerId, per_page: EMPLOYEE_PAYMENTS_PER_PAGE }, signal),
    enabled,
    staleTime: 0,
  });
}
