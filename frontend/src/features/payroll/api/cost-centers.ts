import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { invalidateOnConflict } from "../lib/conflict";
import { payrollApi } from "./client";
import { costCenterKeys } from "./keys";

export type CostCenter = components["schemas"]["CostCenterData"];
export type RegisterCostCenterBody = components["schemas"]["RegisterCostCenterBody"];
export type SectorCosts = components["schemas"]["SectorCostBody"];
export type SectorCost = components["schemas"]["SectorCostData"];

export function useCostCenters() {
  return useQuery({
    queryKey: costCenterKeys.list(),
    queryFn: async ({ signal }): Promise<CostCenter[]> => dataOf(await payrollApi.GET("/payroll/cost-centers", { signal })).data,
  });
}

export function useSectorCosts(competence: string) {
  return useQuery({
    queryKey: costCenterKeys.costs(competence),
    queryFn: async ({ signal }): Promise<SectorCosts> =>
      dataOf(await payrollApi.GET("/payroll/reports/cost-centers", { params: { query: { competence } }, signal })),
    placeholderData: keepPreviousData,
  });
}

function useCostCenterMutation<TVariables>(mutationFn: (variables: TVariables) => Promise<CostCenter>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: costCenterKeys.all }),
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      invalidateOnConflict(queryClient, error, costCenterKeys.all);
    },
  });
}

export function useRegisterCostCenter() {
  return useCostCenterMutation(
    async (body: RegisterCostCenterBody) => dataOf(await payrollApi.POST("/payroll/cost-centers", { body })).data,
  );
}

export function useRenameCostCenter() {
  return useCostCenterMutation(
    async ({ id, version, name }: { id: string; version: number; name: string }) =>
      dataOf(await payrollApi.PATCH("/payroll/cost-centers/{id}", { params: { path: { id } }, body: { version, name } })).data,
  );
}

export function useRemoveCostCenter() {
  return useCostCenterMutation(
    async (id: string) => dataOf(await payrollApi.DELETE("/payroll/cost-centers/{id}", { params: { path: { id } } })).data,
  );
}
