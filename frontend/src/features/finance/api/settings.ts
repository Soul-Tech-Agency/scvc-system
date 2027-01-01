import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { financeSettingsKeys, titleKeys, withdrawalKeys, type WithdrawalListParams } from "./keys";
import { shareholderKeys } from "./shareholder-positions";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type FinanceSettings = components["schemas"]["SettingsData"];
export type FinanceSettingsUpdate = components["schemas"]["SettingsUpdateBody"];
export type UpdateSettingsBody = components["schemas"]["UpdateSettingsBody"];

export const PENDING_WITHDRAWALS_PARAMS: WithdrawalListParams = {
  status: "pending",
  page: 1,
  per_page: 1,
};

export async function fetchFinanceSettings(signal?: AbortSignal): Promise<FinanceSettings> {
  return dataOf(await api.GET("/finance/settings", { signal })).data;
}

export async function updateFinanceSettings(body: UpdateSettingsBody): Promise<FinanceSettingsUpdate> {
  return dataOf(await api.PATCH("/finance/settings", { body }));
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

export function areInputReceiptsActive(settings: FinanceSettings | undefined): boolean {
  return settings?.input_receipts_active === true;
}

export function useFinanceSettings({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...financeSettingsQueryOptions(), enabled });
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
    onSuccess: (saved) => {
      queryClient.setQueryData(financeSettingsKeys.detail(), saved.data);
      queryClient.removeQueries({ queryKey: financeSettingsKeys.defaultDue() });
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: withdrawalKeys.all }),
        queryClient.invalidateQueries({ queryKey: titleKeys.all }),
        queryClient.invalidateQueries({ queryKey: shareholderKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
