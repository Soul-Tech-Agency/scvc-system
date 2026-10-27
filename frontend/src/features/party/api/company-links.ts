import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type CompanyLink = components["schemas"]["CompanyLinkData"];
export type CompanyLinkPage = components["schemas"]["CompanyLinkListBody"];
export type RegisterCompanyLinkBody = components["schemas"]["RegisterCompanyLinkBody"];

export const COMPANY_LINKS_PAGE_SIZE = 100;

export const companyLinkKeys = {
  all: ["company-links"] as const,
  list: (companyId: string) => [...companyLinkKeys.all, "list", companyId] as const,
};

export async function fetchCompanyLinks(signal?: AbortSignal): Promise<CompanyLinkPage> {
  return dataOf(
    await api.GET("/company-links", {
      params: { query: { page: 1, per_page: COMPANY_LINKS_PAGE_SIZE } },
      signal,
    }),
  );
}

export async function registerCompanyLink(body: RegisterCompanyLinkBody): Promise<CompanyLink> {
  return dataOf(await api.POST("/company-links", { body })).data;
}

export async function removeCompanyLink(id: string): Promise<CompanyLink> {
  return dataOf(await api.DELETE("/company-links/{id}", { params: { path: { id } } })).data;
}

export function companyLinksQueryOptions(companyId: string) {
  return queryOptions({
    queryKey: companyLinkKeys.list(companyId),
    queryFn: ({ signal }) => fetchCompanyLinks(signal),
  });
}

export function useCompanyLinks(companyId: string) {
  return useQuery(companyLinksQueryOptions(companyId));
}

export function useRegisterCompanyLink() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerCompanyLink,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: companyLinkKeys.all }),
  });
}

export function useRemoveCompanyLink() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeCompanyLink,
    onSettled: () => queryClient.invalidateQueries({ queryKey: companyLinkKeys.all }),
  });
}
