import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { companyKeys } from "@/lib/account/keys";
import { isApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import {
  partnerKeys,
  partnerListQueryOptions,
  partnerQueryOptions,
  type Partner,
  type PartnerListParams,
} from "@/lib/records/partners";

import { DUPLICATE_PER_PAGE, sameNamePartners } from "./partner-duplicates";

export const REGISTER_PARTNER_PATH = "/partners";

export type RegisterPartnerBody = components["schemas"]["RegisterPartnerBody"];
export type UpdatePartnerBody = components["schemas"]["UpdatePartnerBody"];
export type PartnerPersonKind = components["schemas"]["PartnerPersonKindData"];
export type PartnerPhoneInput = components["schemas"]["PartnerPhoneInput"];
export type PartnerAddressInput = components["schemas"]["PartnerAddressInput"];

export async function registerPartner(body: RegisterPartnerBody, key: string, companyId?: string) {
  const result = await api.POST(REGISTER_PARTNER_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { partner: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function updatePartner(id: string, body: UpdatePartnerBody): Promise<Partner> {
  return dataOf(await api.PATCH("/partners/{id}", { params: { path: { id } }, body })).data;
}

export async function deletePartner(id: string): Promise<Partner> {
  return dataOf(await api.DELETE("/partners/{id}", { params: { path: { id } } })).data;
}

export function usePartners(params: PartnerListParams, enabled = true) {
  return useQuery({
    ...partnerListQueryOptions(params),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function usePartner(id: string, enabled = true) {
  return useQuery({ ...partnerQueryOptions(id), enabled });
}

export function useIncompletePartnersCount(enabled = true) {
  return useQuery({
    ...partnerListQueryOptions({ incomplete: true, per_page: 1 }),
    select: (page) => page.meta.total,
    enabled,
  });
}

export async function findSameNamePartners(
  queryClient: QueryClient,
  name: string,
): Promise<Partner[]> {
  const page = await queryClient.fetchQuery({
    ...partnerListQueryOptions({ search: name, per_page: DUPLICATE_PER_PAGE }),
    staleTime: 0,
    networkMode: "always",
  });
  return sameNamePartners(name, page.data);
}

export function refreshPermissionsOnForbidden(queryClient: QueryClient, error: unknown): void {
  if (isApiError(error) && error.status === 403) {
    void queryClient.invalidateQueries({ queryKey: companyKeys.all });
  }
}

export function useRegisterPartner() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_PARTNER_PATH);
  const refresh = () => queryClient.invalidateQueries({ queryKey: partnerKeys.lists() });
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterPartnerBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerPartner(body, key, companyId), answerLost)),
    onSuccess: refresh,
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refresh();
      refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUpdatePartner(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdatePartnerBody) => updatePartner(id, body),
    onSuccess: (partner) => {
      queryClient.setQueryData(partnerKeys.detail(id), partner);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: partnerKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: partnerKeys.details(), refetchType: "none" }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemovePartner() {
  const queryClient = useQueryClient();
  const refresh = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: partnerKeys.lists() }),
      queryClient.invalidateQueries({ queryKey: partnerKeys.details(), refetchType: "none" }),
    ]);
  return useMutation({
    mutationFn: deletePartner,
    onSuccess: refresh,
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      if (isApiError(error) && error.status === 404) void refresh();
    },
  });
}
