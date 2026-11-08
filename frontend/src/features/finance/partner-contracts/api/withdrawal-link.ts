import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";

import { partnerApi } from "./client";
import { partnerContractKeys } from "./keys";

type Target = { withdrawalId: string; partnerContractId: string };
type LinkTarget = { withdrawalId: string; partnerContractId: string; currentPartnerContractId: string | null };

export function useRefreshAfterLink() {
  const queryClient = useQueryClient();
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: ["finance", "withdrawals"] }),
      queryClient.invalidateQueries({ queryKey: partnerContractKeys.all }),
      queryClient.invalidateQueries({ queryKey: ["finance", "harvest-position"] }),
    ]);
}

export function useLinkWithdrawal() {
  const queryClient = useQueryClient();
  const refresh = useRefreshAfterLink();
  return useMutation({
    mutationFn: async ({ withdrawalId, partnerContractId, currentPartnerContractId }: LinkTarget) =>
      dataOf(
        await partnerApi.PUT("/withdrawals/{id}/partner-contract", {
          params: { path: { id: withdrawalId } },
          body: { partner_contract_id: partnerContractId, current_partner_contract_id: currentPartnerContractId },
        }),
      ).data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: refresh,
  });
}

export function useUnlinkWithdrawal() {
  const queryClient = useQueryClient();
  const refresh = useRefreshAfterLink();
  return useMutation({
    mutationFn: async ({ withdrawalId, partnerContractId }: Target) =>
      dataOf(
        await partnerApi.DELETE("/withdrawals/{id}/partner-contract", {
          params: { path: { id: withdrawalId }, query: { partner_contract_id: partnerContractId } },
        }),
      ).data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: refresh,
  });
}

export function useLinkable(withdrawalId: string | null) {
  return useQuery({
    queryKey: partnerContractKeys.linkable(withdrawalId ?? ""),
    queryFn: async ({ signal }) =>
      dataOf(
        await partnerApi.GET("/partner-contracts/linkable", {
          params: { query: { withdrawal_id: withdrawalId ?? "" } },
          signal,
        }),
      ).data,
    enabled: withdrawalId !== null,
    staleTime: 0,
  });
}
