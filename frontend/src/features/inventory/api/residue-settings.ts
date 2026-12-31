import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { grainDebtKeys } from "./grain-debts";
import { residueReportKeys } from "./residue-report";

export type ResidueSetting = components["schemas"]["ResidueSettingData"];
export type ResidueSettingItem = components["schemas"]["ResidueSettingItemBody"];

export const residueSettingKeys = { all: ["residue-settings"] as const };

export async function fetchResidueSettings(signal?: AbortSignal): Promise<ResidueSetting[]> {
  return dataOf(await api.GET("/residue-settings", { signal })).data;
}

export async function updateResidueSettings(body: ResidueSettingItem[]): Promise<ResidueSetting[]> {
  return dataOf(await api.PUT("/residue-settings", { body })).data;
}

export function residueSettingsQueryOptions() {
  return queryOptions({
    queryKey: residueSettingKeys.all,
    queryFn: ({ signal }) => fetchResidueSettings(signal),
    gcTime: 0,
  });
}

export function useResidueSettings() {
  return useQuery(residueSettingsQueryOptions());
}

export function useUpdateResidueSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: updateResidueSettings,
    onSuccess: (settings) => {
      queryClient.setQueryData(residueSettingKeys.all, settings);
      void queryClient.invalidateQueries({ queryKey: residueReportKeys.all });
      return queryClient.invalidateQueries({ queryKey: grainDebtKeys.lists() });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
