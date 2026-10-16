import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { partnerTaxProfileKeys } from "./partner-tax-profiles";
import { taxRuleKeys } from "./tax-rules";

export type TaxProfile = components["schemas"]["TaxProfileData"];
export type TaxProfilePage = components["schemas"]["TaxProfileListBody"];

export const TAX_PROFILE_PAGE_SIZE = 100;

export const taxProfileKeys = {
  all: ["tax-profiles"] as const,
  lists: () => [...taxProfileKeys.all, "list"] as const,
  list: (page: number) => [...taxProfileKeys.lists(), { page }] as const,
};

export async function fetchTaxProfiles(page: number, signal?: AbortSignal): Promise<TaxProfilePage> {
  return dataOf(
    await api.GET("/tax-profiles", {
      params: { query: { page, per_page: TAX_PROFILE_PAGE_SIZE } },
      signal,
    }),
  );
}

export async function registerTaxProfile(name: string): Promise<TaxProfile> {
  return dataOf(await api.POST("/tax-profiles", { body: { name } })).data;
}

export async function renameTaxProfile(id: string, name: string): Promise<TaxProfile> {
  return dataOf(
    await api.PATCH("/tax-profiles/{id}", { params: { path: { id } }, body: { name } }),
  ).data;
}

export async function removeTaxProfile(id: string): Promise<TaxProfile> {
  return dataOf(await api.DELETE("/tax-profiles/{id}", { params: { path: { id } } })).data;
}

export function taxProfilesQueryOptions(page = 1) {
  return queryOptions({
    queryKey: taxProfileKeys.list(page),
    queryFn: ({ signal }) => fetchTaxProfiles(page, signal),
  });
}

export function useTaxProfiles({ page = 1, enabled = true }: { page?: number; enabled?: boolean } = {}) {
  return useQuery({ ...taxProfilesQueryOptions(page), enabled });
}

function useProfileChange<TVariables>(mutationFn: (variables: TVariables) => Promise<TaxProfile>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: taxProfileKeys.all }),
        queryClient.invalidateQueries({ queryKey: taxRuleKeys.all }),
        queryClient.invalidateQueries({ queryKey: partnerTaxProfileKeys.all }),
      ]),
  });
}

export function useRegisterTaxProfile() {
  return useProfileChange(registerTaxProfile);
}

export function useRenameTaxProfile(id: string) {
  return useProfileChange((name: string) => renameTaxProfile(id, name));
}

export function useRemoveTaxProfile() {
  return useProfileChange(removeTaxProfile);
}
