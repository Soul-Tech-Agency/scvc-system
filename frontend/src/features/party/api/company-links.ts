import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { companyHeader } from "@/lib/records/scope";

export type CompanyLink = components["schemas"]["CompanyLinkData"];
export type CompanyLinkPage = components["schemas"]["CompanyLinkListBody"];
export type RegisterCompanyLinkBody = components["schemas"]["RegisterCompanyLinkBody"];

export const COMPANY_LINKS_PAGE_SIZE = 100;

export const companyLinkKeys = {
  all: ["company-links"] as const,
  list: (companyId: string) => [...companyLinkKeys.all, "list", companyId] as const,
};

export async function fetchCompanyLinks(
  companyId: string,
  signal?: AbortSignal,
): Promise<CompanyLinkPage> {
  return dataOf(
    await api.GET("/company-links", {
      params: {
        query: { page: 1, per_page: COMPANY_LINKS_PAGE_SIZE },
        header: companyHeader({ companyId }),
      },
      signal,
    }),
  );
}

export async function registerCompanyLink(
  companyId: string,
  body: RegisterCompanyLinkBody,
): Promise<CompanyLink> {
  return dataOf(
    await api.POST("/company-links", { params: { header: companyHeader({ companyId }) }, body }),
  ).data;
}

export async function removeCompanyLink(companyId: string, id: string): Promise<CompanyLink> {
  return dataOf(
    await api.DELETE("/company-links/{id}", {
      params: { path: { id }, header: companyHeader({ companyId }) },
    }),
  ).data;
}

export function companyLinksQueryOptions(companyId: string) {
  return queryOptions({
    queryKey: companyLinkKeys.list(companyId),
    queryFn: ({ signal }) => fetchCompanyLinks(companyId, signal),
  });
}

export function useCompanyLinks(companyId: string) {
  return useQuery(companyLinksQueryOptions(companyId));
}

export function useRegisterCompanyLink(companyId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: RegisterCompanyLinkBody) => registerCompanyLink(companyId, body),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: companyLinkKeys.all }),
  });
}

export function useRemoveCompanyLink(companyId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => removeCompanyLink(companyId, id),
    onSettled: () => queryClient.invalidateQueries({ queryKey: companyLinkKeys.all }),
  });
}
