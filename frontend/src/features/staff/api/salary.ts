import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { salaryKeys } from "./keys";

export type SalaryPreviewParams = NonNullable<operations["staff_employee_salary_preview"]["parameters"]["query"]>;

export type SalaryPreview = components["schemas"]["SalaryPreviewData"];

export type SalaryLaunch = components["schemas"]["SalaryLaunchData"];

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

export function useSalaryPreview(params: SalaryPreviewParams | null, companyId?: string) {
  return useQuery({
    queryKey: salaryKeys.preview(params),
    queryFn: ({ signal }) => fetchSalaryPreview(params as SalaryPreviewParams, companyId, signal),
    enabled: params !== null,
    placeholderData: keepPreviousData,
    retry: false,
    staleTime: 60_000,
  });
}

export function useSalaryLaunches(id: string, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: salaryKeys.launches(id),
    queryFn: ({ signal }) => fetchSalaryLaunches(id, signal),
    enabled,
  });
}
