import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isLostAnswer, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";

import type { components } from "@/lib/api/schema";
import { SHARING_KEY, type SharingLink } from "@/lib/sharing-links";
import { useRegisterWithKey } from "../../api/card-entries";
import { FINANCE_SCOPE, financeKeys, inCompany } from "../../api/keys";
import { reversalApi, type Reversal } from "../../api/reversals";
import { REGISTER_SETTLEMENT_PATH, refreshAfterSettlement } from "../../api/settlements";

export { SHARING_KEY, sharingLinksQueryOptions, useSharingLinks } from "@/lib/sharing-links";
export type { SharingLink } from "@/lib/sharing-links";
type RawLink = components["schemas"]["SharingLinkData"];
type RawPayment = components["schemas"]["IntercompanyPaymentData"];

export type AccountOffer = RawLink["offered_by_us"][number];

export type OfferedAccount = components["schemas"]["OfferedAccountData"];
export type RegisterIntercompanyPaymentBody = components["schemas"]["RegisterIntercompanyPaymentBody"];

export type IntercompanyPayment = RawPayment;

export const OFFERED_KEY = [FINANCE_SCOPE, "offered-accounts"] as const;

export async function fetchOfferedAccounts(signal?: AbortSignal, companyId?: string): Promise<OfferedAccount[]> {
  return dataOf(await api.GET("/offered-accounts", { signal, headers: companyHeaders(companyId) })).data;
}

export function offeredAccountsQueryOptions(companyId?: string) {
  return queryOptions({
    queryKey: inCompany(OFFERED_KEY, companyId),
    queryFn: ({ signal }) => fetchOfferedAccounts(signal, companyId),
  });
}

const INTERCOMPANY_PAYMENTS_KEY = [FINANCE_SCOPE, "intercompany-payments"] as const;

export function intercompanyPaymentQueryOptions(id: string, companyId?: string) {
  return queryOptions({
    queryKey: inCompany([...INTERCOMPANY_PAYMENTS_KEY, id] as const, companyId),
    queryFn: async ({ signal }) => {
      return dataOf(
        await api.GET("/intercompany-payments/{id}", {
          params: { path: { id } },
          signal,
          headers: companyHeaders(companyId),
        }),
      ).data;
    },
  });
}

export function useIntercompanyPayment(id: string | null, { enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {}) {
  return useQuery({ ...intercompanyPaymentQueryOptions(id ?? "", companyId), enabled: enabled && id !== null, retry: false });
}

export function useOfferedAccounts({ enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {}) {
  const queryClient = useQueryClient();
  return useQuery({
    ...offeredAccountsQueryOptions(companyId),
    queryFn: async ({ signal }) => {
      try {
        return await fetchOfferedAccounts(signal, companyId);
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
    return dataOf(await api.POST("/sharing-links", { body: { company_id: companyId } })).data;
  });
}

export function useRemoveLink() {
  return useLinkMutation(async (id: string) => {
    await api.DELETE("/sharing-links/{id}", { params: { path: { id } } });
  });
}

export function useOfferAccount() {
  return useLinkMutation(async ({ linkId, accountId }: { linkId: string; accountId: string }) => {
    return dataOf(
      await api.POST("/sharing-links/{id}/offers", {
        params: { path: { id: linkId } },
        body: { account_id: accountId },
      }),
    ).data;
  });
}

export function useWithdrawOffer() {
  return useLinkMutation(async ({ linkId, accountId }: { linkId: string; accountId: string }) => {
    await api.DELETE("/sharing-links/{id}/offers/{account_id}", {
      params: { path: { id: linkId, account_id: accountId } },
    });
  });
}

export function useRegisterIntercompanyPayment() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(REGISTER_SETTLEMENT_PATH);
  return useMutation({
    mutationFn: ({
      companyId,
      answerLost,
      ...body
    }: RegisterIntercompanyPaymentBody & { companyId?: string; answerLost?: boolean }) => {
      const key = keyOf(body.title_id, companyId);
      return key.send(async (value) => {
        const result = await api.POST("/intercompany-payments", {
          body,
          headers: { ...companyHeaders(key.companyId), "Idempotency-Key": value },
        });
        return refuseUnexpectedRepeat(
          { payment: dataOf(result).data, alreadySaved: result.response.status === 200 },
          answerLost,
        );
      });
    },
    onSuccess: () => refreshAfterSettlement(queryClient),
    onError: (error) => {
      if (isLostAnswer(error)) void refreshAfterSettlement(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export const INTERCOMPANY_REFUND_PATH = "/intercompany-payments/{id}/refunds";

export function leftToRefund(payment: Pick<IntercompanyPayment, "net" | "refunds">): number {
  return payment.refunds.reduce((left, refund) => left - refund.amount, payment.net);
}

export function useRegisterIntercompanyRefund() {
  return useRegisterWithKey(
    INTERCOMPANY_REFUND_PATH,
    async (id, body: components["schemas"]["RegisterIntercompanyRefundBody"], headers) => {
      const result = await api.POST(INTERCOMPANY_REFUND_PATH, { params: { path: { id }, header: headers }, body, headers });
      const status: number = result.response.status;
      return { refund: dataOf(result).data, alreadySaved: status === 200 };
    },
  );
}

export function useRemoveIntercompanyRefund(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      await api.DELETE("/intercompany-refunds/{id}", { params: { path: { id } }, headers: companyHeaders(companyId) });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
  });
}

export function useRemoveIntercompanyPayment(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, reason }: Reversal) => {
      await reversalApi.DELETE("/intercompany-payments/{id}", {
        params: { path: { id } },
        body: { reason },
        headers: companyHeaders(companyId),
      });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        refreshAfterSettlement(queryClient),
        queryClient.invalidateQueries({ queryKey: INTERCOMPANY_PAYMENTS_KEY }),
      ]),
  });
}
