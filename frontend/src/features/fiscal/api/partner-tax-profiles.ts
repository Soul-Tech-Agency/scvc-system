import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

export type PartnerTaxProfile = components["schemas"]["PartnerTaxProfileData"];
export type PartnerTaxProfilePage = components["schemas"]["PartnerTaxProfileListBody"];
export type PartnerTaxProfileListParams = NonNullable<
  operations["fiscal_partner_tax_profile_list"]["parameters"]["query"]
>;

export const partnerTaxProfileKeys = {
  all: ["partner-tax-profiles"] as const,
  lists: () => [...partnerTaxProfileKeys.all, "list"] as const,
  list: (params: PartnerTaxProfileListParams) => [...partnerTaxProfileKeys.lists(), params] as const,
  details: () => [...partnerTaxProfileKeys.all, "detail"] as const,
  detail: (partnerId: string) => [...partnerTaxProfileKeys.details(), partnerId] as const,
};

export async function fetchPartnerTaxProfiles(
  params: PartnerTaxProfileListParams,
  signal?: AbortSignal,
): Promise<PartnerTaxProfilePage> {
  return dataOf(await api.GET("/partner-tax-profiles", { params: { query: params }, signal }));
}

export async function fetchPartnerTaxProfile(partnerId: string, signal?: AbortSignal): Promise<PartnerTaxProfile> {
  return dataOf(
    await api.GET("/partner-tax-profiles/{partner_id}", {
      params: { path: { partner_id: partnerId } },
      signal,
    }),
  ).data;
}

export async function updatePartnerTaxProfile(
  partnerId: string,
  profileId: string | null,
): Promise<PartnerTaxProfile> {
  return dataOf(
    await api.PATCH("/partner-tax-profiles/{partner_id}", {
      params: { path: { partner_id: partnerId } },
      body: { profile_id: profileId },
    }),
  ).data;
}

export function partnerTaxProfileQueryOptions(partnerId: string) {
  return queryOptions({
    queryKey: partnerTaxProfileKeys.detail(partnerId),
    queryFn: ({ signal }) => fetchPartnerTaxProfile(partnerId, signal),
  });
}

export function usePartnerTaxProfiles(params: PartnerTaxProfileListParams) {
  return useQuery({
    queryKey: partnerTaxProfileKeys.list(params),
    queryFn: ({ signal }) => fetchPartnerTaxProfiles(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function usePartnerTaxProfile(partnerId: string | null) {
  return useQuery({
    ...partnerTaxProfileQueryOptions(partnerId ?? ""),
    enabled: partnerId !== null,
  });
}

export function useUpdatePartnerTaxProfile() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ partnerId, profileId }: { partnerId: string; profileId: string | null }) =>
      updatePartnerTaxProfile(partnerId, profileId),
    onSuccess: (profile) => {
      queryClient.setQueryData(partnerTaxProfileKeys.detail(profile.partner_id), profile);
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: partnerTaxProfileKeys.lists() }),
  });
}
