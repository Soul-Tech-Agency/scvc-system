import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";

import { partnerApi } from "./client";
import { partnerContractKeys } from "./keys";

type Target = { withdrawalId: string; version: number };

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
    mutationFn: async ({ withdrawalId, version, partnerContractId }: Target & { partnerContractId: string }) =>
      dataOf(
        await partnerApi.PUT("/withdrawals/{id}/partner-contract", {
          params: { path: { id: withdrawalId } },
          body: { partner_contract_id: partnerContractId, version },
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
    mutationFn: async ({ withdrawalId, version }: Target) =>
      dataOf(
        await partnerApi.DELETE("/withdrawals/{id}/partner-contract", {
          params: { path: { id: withdrawalId }, query: { version } },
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
