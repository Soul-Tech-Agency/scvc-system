import { queryOptions, useQuery } from "@tanstack/react-query";

import { COMPANY_HEADER, api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { accountKeys, companyKeys } from "./keys";

export type Me = components["schemas"]["UserData"];
export type Company = components["schemas"]["CompanyData"];
export type CompanyKindValue = components["schemas"]["CompanyKind"];

export const COMPANIES_PAGE_SIZE = 100;

export async function fetchMe(signal?: AbortSignal): Promise<Me> {
  return dataOf(await api.GET("/me", { signal })).data;
}

export async function fetchCompanies(signal?: AbortSignal): Promise<Company[]> {
  const result = await api.GET("/companies", {
    params: { query: { per_page: COMPANIES_PAGE_SIZE } },
    signal,
  });
  return dataOf(result).data;
}

export async function fetchCompany(companyId: string, signal?: AbortSignal): Promise<Company> {
  const result = await api.GET("/company", {
    params: { header: { [COMPANY_HEADER]: companyId } },
    signal,
  });
  return dataOf(result).data;
}

export function meQueryOptions() {
  return queryOptions({
    queryKey: accountKeys.me(),
    queryFn: ({ signal }) => fetchMe(signal),
  });
}

export function companiesQueryOptions() {
  return queryOptions({
    queryKey: accountKeys.companies(),
    queryFn: ({ signal }) => fetchCompanies(signal),
  });
}

export function companyQueryOptions(companyId: string) {
  return queryOptions({
    queryKey: companyKeys.detail(companyId),
    queryFn: ({ signal }) => fetchCompany(companyId, signal),
  });
}

export function useMe() {
  return useQuery(meQueryOptions());
}

export function useCompanies() {
  return useQuery(companiesQueryOptions());
}
