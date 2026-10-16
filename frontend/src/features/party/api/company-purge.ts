import {
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { accountKeys } from "@/lib/account/keys";
import {
  COMPANIES_PAGE_SIZE,
  companyQueryOptions,
  type Company,
  type CompanyPurge,
} from "@/lib/account/queries";
import { COMPANY_HEADER, api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import type { CompanyPurgeRequest, PurgeTarget } from "@/lib/records/company-purge";

export type PurgeChannel = components["schemas"]["Channel"];
export type ConfirmedCompanyPurge = components["schemas"]["ConfirmedCompanyPurgeData"];
export type RemovedCompaniesPage = components["schemas"]["CompanyListBody"];

export const REMOVED_COMPANIES_PAGE_SIZE = COMPANIES_PAGE_SIZE;

export const removedCompanyKeys = {
  all: () => accountKeys.removedCompanies(),
  page: (page: number) => [...accountKeys.removedCompanies(), "list", page] as const,
  item: (companyId: string) => [...accountKeys.removedCompanies(), "item", companyId] as const,
};

export async function requestCompanyPurge(
  target: PurgeTarget,
  channel: PurgeChannel,
): Promise<CompanyPurgeRequest> {
  if (target.kind === "active") {
    const result = await api.POST("/company/purge", {
      params: { header: { [COMPANY_HEADER]: target.companyId } },
      body: { channel },
    });
    return dataOf(result).data;
  }
  const result = await api.POST("/companies/{id}/purge", {
    params: { path: { id: target.companyId } },
    body: { channel },
  });
  return dataOf(result).data;
}

export async function confirmCompanyPurge(body: {
  purge_request_id: string;
  code: string;
}): Promise<ConfirmedCompanyPurge> {
  return dataOf(await api.POST("/auth/company-purge-confirmations", { body })).data;
}

export async function fetchRemovedCompanies(
  page: number,
  signal?: AbortSignal,
): Promise<RemovedCompaniesPage> {
  const result = await api.GET("/companies", {
    params: { query: { removed: true, page, per_page: REMOVED_COMPANIES_PAGE_SIZE } },
    signal,
  });
  return dataOf(result);
}

export async function findRemovedCompany(
  companyId: string,
  signal?: AbortSignal,
): Promise<Company | null> {
  for (let page = 1; ; page += 1) {
    const body = await fetchRemovedCompanies(page, signal);
    const found = body.data.find((company) => company.id === companyId);
    if (found) return found;
    if (body.data.length === 0 || page * REMOVED_COMPANIES_PAGE_SIZE >= body.meta.total) return null;
  }
}

export function removedCompanyQueryOptions(companyId: string) {
  return queryOptions({
    queryKey: removedCompanyKeys.item(companyId),
    queryFn: ({ signal }) => findRemovedCompany(companyId, signal),
  });
}

export function useRemovedCompany(companyId: string) {
  return useQuery(removedCompanyQueryOptions(companyId));
}

export function removedCompaniesQueryOptions(page = 1) {
  return queryOptions({
    queryKey: removedCompanyKeys.page(page),
    queryFn: ({ signal }) => fetchRemovedCompanies(page, signal),
  });
}

export function useRemovedCompanies(page = 1) {
  const queryClient = useQueryClient();
  return useQuery({
    ...removedCompaniesQueryOptions(page),
    queryFn: async ({ signal }) => {
      const body = await fetchRemovedCompanies(page, signal);
      queryClient.setQueryData(accountKeys.removedCompaniesPresence(), body.meta.total > 0);
      return body;
    },
  });
}

export function useRequestCompanyPurge(target: PurgeTarget) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (channel: PurgeChannel) => requestCompanyPurge(target, channel),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: removedCompanyKeys.all() });
    },
  });
}

export function useConfirmCompanyPurge() {
  return useMutation({ mutationFn: confirmCompanyPurge });
}

export async function readCompanyPurge(
  queryClient: QueryClient,
  target: PurgeTarget,
): Promise<CompanyPurge | null> {
  if (target.kind === "active") {
    const company = await queryClient.fetchQuery({
      ...companyQueryOptions(target.companyId),
      staleTime: 0,
    });
    return company.purge;
  }
  const company = await queryClient.fetchQuery({
    ...removedCompanyQueryOptions(target.companyId),
    staleTime: 0,
  });
  return company?.purge ?? null;
}

export function rereadCompanyPurge(queryClient: QueryClient, target: PurgeTarget): Promise<void> {
  return target.kind === "active"
    ? queryClient.invalidateQueries({ queryKey: companyQueryOptions(target.companyId).queryKey })
    : queryClient.invalidateQueries({ queryKey: removedCompanyKeys.all() });
}
