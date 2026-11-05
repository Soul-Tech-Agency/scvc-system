import { keepPreviousData, useQuery } from "@tanstack/react-query";
import createClient from "openapi-fetch";

import { API_BASE_URL, apiMiddleware, dataOf } from "@/lib/api/client";

import { salaryKeys } from "./keys";
import type { SalaryLaunchesBody, SalaryPaths, SalaryPreviewBody, SalaryPreviewParams } from "./salary-types";

// TODO: replace with `api` from "@/lib/api/client" after S4 (schema.ts will carry these paths).
const salaryApi = createClient<SalaryPaths>({ baseUrl: API_BASE_URL, credentials: "include" });
salaryApi.use(apiMiddleware);

export const SALARY_LAUNCHES_PAGE_SIZE = 12;

export async function fetchSalaryPreview(params: SalaryPreviewParams, signal?: AbortSignal): Promise<SalaryPreviewBody["data"]> {
  return dataOf(await salaryApi.GET("/employees/salary-preview", { params: { query: params }, signal })).data;
}

export async function fetchSalaryLaunches(id: string, signal?: AbortSignal): Promise<SalaryLaunchesBody> {
  return dataOf(
    await salaryApi.GET("/employees/{id}/salary-launches", {
      params: { path: { id }, query: { page: 1, per_page: SALARY_LAUNCHES_PAGE_SIZE } },
      signal,
    }),
  );
}

export function useSalaryPreview(params: SalaryPreviewParams | null) {
  return useQuery({
    queryKey: salaryKeys.preview(params),
    queryFn: ({ signal }) => fetchSalaryPreview(params as SalaryPreviewParams, signal),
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
