import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import createClient from "openapi-fetch";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { API_BASE_URL, apiMiddleware, dataOf } from "@/lib/api/client";

import type { components, paths } from "../../api/shared-accounts-contract";
import { FINANCE_SCOPE } from "../../api/keys";
import { refreshAfterSettlement } from "../../api/settlements";

export const sharedApi = createClient<paths>({ baseUrl: API_BASE_URL, credentials: "include" });
sharedApi.use(apiMiddleware);

export type SharedPaths = paths;
type RawLink = components["schemas"]["SharingLink"];
type RawPayment = components["schemas"]["IntercompanyPayment"];

export type AccountOffer = { account_id: string; account_name: string };

export type SharingLink = {
  id: string;
  other_company: { name: string };
  shared_owner: boolean;
  created_at: string;
  offered_by_us: AccountOffer[];
  offered_to_us: AccountOffer[];
};

export type OfferedAccount = components["schemas"]["OfferedAccount"];
export type RegisterIntercompanyPaymentBody = components["schemas"]["RegisterIntercompanyPaymentBody"];

export type IntercompanyPayment = Omit<RawPayment, "other_company_purged"> & { other_company_purged: boolean };

function offersOf(rows: RawLink["offered_by_us"]): AccountOffer[] {
  return rows.flatMap((row) =>
    row.account_id !== undefined ? [{ account_id: row.account_id, account_name: row.account_name ?? "" }] : [],
  );
}

export function linkOf(raw: RawLink): SharingLink {
  return {
    id: raw.id,
    other_company: raw.other_company,
    shared_owner: raw.shared_owner ?? true,
    created_at: raw.created_at,
    offered_by_us: offersOf(raw.offered_by_us),
    offered_to_us: offersOf(raw.offered_to_us),
  };
}

export function paymentOf(raw: RawPayment): IntercompanyPayment {
  return { ...raw, other_company_purged: raw.other_company_purged ?? false };
}

export const SHARING_KEY = [FINANCE_SCOPE, "sharing-links"] as const;
export const OFFERED_KEY = [FINANCE_SCOPE, "offered-accounts"] as const;

export function sharingLinksQueryOptions() {
  return queryOptions({
    queryKey: SHARING_KEY,
    queryFn: async ({ signal }) => {
      const body = dataOf(await sharedApi.GET("/sharing-links", { signal }));
      return (body.data ?? []).map(linkOf);
    },
  });
}

export async function fetchOfferedAccounts(signal?: AbortSignal): Promise<OfferedAccount[]> {
  return dataOf(await sharedApi.GET("/offered-accounts", { signal })).data ?? [];
}

export function offeredAccountsQueryOptions() {
  return queryOptions({
    queryKey: OFFERED_KEY,
    queryFn: ({ signal }) => fetchOfferedAccounts(signal),
  });
}

export function useSharingLinks({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...sharingLinksQueryOptions(), enabled });
}

export function intercompanyPaymentQueryOptions(id: string) {
  return queryOptions({
    queryKey: [FINANCE_SCOPE, "intercompany-payments", id] as const,
    queryFn: async ({ signal }) => {
      const body = dataOf(await sharedApi.GET("/intercompany-payments/{id}", { params: { path: { id } }, signal }));
      if (!body.data) throw new Error("empty");
      return paymentOf(body.data);
    },
  });
}

export function useIntercompanyPayment(id: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...intercompanyPaymentQueryOptions(id ?? ""), enabled: enabled && id !== null, retry: false });
}

export function useOfferedAccounts({ enabled = true }: { enabled?: boolean } = {}) {
  const queryClient = useQueryClient();
  return useQuery({
    ...offeredAccountsQueryOptions(),
    queryFn: async ({ signal }) => {
      try {
        return await fetchOfferedAccounts(signal);
      } catch (error) {
        refreshPermissionsOnForbidden(queryClient, error);
        throw error;
      }
    },
    enabled,
    retry: false,
  });
}

function useLinkMutation<TVariables, TResult>(fn: (variables: TVariables) => Promise<TResult>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: SHARING_KEY }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRegisterLink() {
  return useLinkMutation(async (companyId: string) => {
    const result = dataOf(await sharedApi.POST("/sharing-links", { body: { company_id: companyId } }));
    if (!result.data) throw new Error("empty");
    return linkOf(result.data);
  });
}

export function useRemoveLink() {
  return useLinkMutation(async (id: string) => {
    await sharedApi.DELETE("/sharing-links/{id}", { params: { path: { id } } });
  });
}

export function useOfferAccount() {
  return useLinkMutation(async ({ linkId, accountId }: { linkId: string; accountId: string }) => {
    const result = dataOf(
      await sharedApi.POST("/sharing-links/{id}/offers", {
        params: { path: { id: linkId } },
        body: { account_id: accountId },
      }),
    );
    if (!result.data) throw new Error("empty");
    return linkOf(result.data);
  });
}

export function useWithdrawOffer() {
  return useLinkMutation(async ({ linkId, accountId }: { linkId: string; accountId: string }) => {
    await sharedApi.DELETE("/sharing-links/{id}/offers/{account_id}", {
      params: { path: { id: linkId, account_id: accountId } },
    });
  });
}

export function useRegisterIntercompanyPayment() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: RegisterIntercompanyPaymentBody) => {
      const result = dataOf(await sharedApi.POST("/intercompany-payments", { body }));
      if (!result.data) throw new Error("empty");
      return paymentOf(result.data);
    },
    onSuccess: () => refreshAfterSettlement(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveIntercompanyPayment() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      await sharedApi.DELETE("/intercompany-payments/{id}", { params: { path: { id } } });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterSettlement(queryClient),
  });
}
