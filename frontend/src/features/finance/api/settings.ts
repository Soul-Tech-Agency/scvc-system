import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { financeSettingsKeys, harvestPositionKeys, receivingCapacityKeys, titleKeys, withdrawalKeys, type WithdrawalListParams } from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type FinanceSettings = components["schemas"]["SettingsData"];
export type UpdateSettingsBody = components["schemas"]["UpdateSettingsBody"];

export const PENDING_WITHDRAWALS_PARAMS: WithdrawalListParams = {
  status: "pending",
  page: 1,
  per_page: 1,
};

export async function fetchFinanceSettings(signal?: AbortSignal): Promise<FinanceSettings> {
  return dataOf(await api.GET("/finance/settings", { signal })).data;
}

export async function updateFinanceSettings(body: UpdateSettingsBody): Promise<FinanceSettings> {
  return dataOf(await api.PATCH("/finance/settings", { body })).data;
}

export async function countWithdrawals(
  params: WithdrawalListParams,
  signal?: AbortSignal,
): Promise<number> {
  return dataOf(await api.GET("/withdrawals", { params: { query: params }, signal })).meta.total;
}

export function financeSettingsQueryOptions() {
  return queryOptions({
    queryKey: financeSettingsKeys.detail(),
    queryFn: ({ signal }) => fetchFinanceSettings(signal),
  });
}

export function useFinanceSettings() {
  return useQuery(financeSettingsQueryOptions());
}

export function usePendingWithdrawalCount({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: [...withdrawalKeys.list(PENDING_WITHDRAWALS_PARAMS), "count"] as const,
    queryFn: ({ signal }) => countWithdrawals(PENDING_WITHDRAWALS_PARAMS, signal),
    enabled,
  });
}

export function useUpdateFinanceSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: updateFinanceSettings,
    onSuccess: (settings) => {
      queryClient.setQueryData(financeSettingsKeys.detail(), settings);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: withdrawalKeys.all }),
        queryClient.invalidateQueries({ queryKey: titleKeys.all }),
        queryClient.invalidateQueries({ queryKey: receivingCapacityKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestPositionKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
