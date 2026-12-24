import { queryOptions, useQuery } from "@tanstack/react-query";

import { COMPANY_HEADER, api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { accountKeys, companyKeys } from "./keys";

export type Me = components["schemas"]["UserData"];
export type Company = components["schemas"]["CompanyData"];
export type CompanyKindValue = components["schemas"]["CompanyKind"];

export type CompanyExport = components["schemas"]["CompanyExportData"];
export type CompanyPurge = components["schemas"]["CompanyPurgeData"];

export const COMPANIES_PAGE_SIZE = 100;
export const SHELL_ENTRY_STALE_TIME = 5 * 60_000;
const ACTIVE_EXPORT_STATUSES: ReadonlySet<CompanyExport["status"]> = new Set(["building", "ready"]);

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

export const ACCESS_CHECK_INTERVAL = 15_000;

export function useCompaniesUntilTheFirst() {
  return useQuery({
    ...companiesQueryOptions(),
    refetchInterval: (query) => (query.state.data?.length === 0 ? ACCESS_CHECK_INTERVAL : false),
    refetchOnWindowFocus: (query) => (query.state.data?.length === 0 ? "always" : true),
  });
}

export async function fetchHasRemovedCompanies(signal?: AbortSignal): Promise<boolean> {
  const result = await api.GET("/companies", {
    params: { query: { removed: true, per_page: 1 } },
    signal,
  });
  return dataOf(result).meta.total > 0;
}

export async function fetchHasActiveExports(signal?: AbortSignal): Promise<boolean> {
  const result = await api.GET("/company-exports", {
    params: { query: { per_page: COMPANIES_PAGE_SIZE } },
    signal,
  });
  return dataOf(result).data.some((item) => ACTIVE_EXPORT_STATUSES.has(item.status));
}

export function removedCompaniesPresenceOptions() {
  return queryOptions({
    queryKey: accountKeys.removedCompaniesPresence(),
    queryFn: ({ signal }) => fetchHasRemovedCompanies(signal),
    staleTime: SHELL_ENTRY_STALE_TIME,
    retry: false,
  });
}

export function activeExportsPresenceOptions() {
  return queryOptions({
    queryKey: accountKeys.companyExportsPresence(),
    queryFn: ({ signal }) => fetchHasActiveExports(signal),
    staleTime: SHELL_ENTRY_STALE_TIME,
    retry: false,
  });
}

export function useHasRemovedCompanies(): boolean {
  return useQuery(removedCompaniesPresenceOptions()).data === true;
}

export function useHasActiveExports(): boolean {
  return useQuery(activeExportsPresenceOptions()).data === true;
}
