import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { payrollApi } from "./client";
import { allocationKeys, costCenterKeys } from "./keys";

export type AllocationRow = components["schemas"]["AllocationRowData"];
export type SetAllocationBody = components["schemas"]["SetAllocationBody"];

export function useAllocations(competence: string) {
  return useQuery({
    queryKey: allocationKeys.month(competence),
    queryFn: async ({ signal }): Promise<AllocationRow[]> =>
      dataOf(await payrollApi.GET("/payroll/allocations", { params: { query: { competence } }, signal })).data,
    placeholderData: keepPreviousData,
  });
}

export function useSetAllocation() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ employeeId, body }: { employeeId: string; body: SetAllocationBody }) =>
      dataOf(await payrollApi.PUT("/payroll/allocations/{employee_id}", { params: { path: { employee_id: employeeId } }, body })).data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: allocationKeys.all }),
        queryClient.invalidateQueries({ queryKey: costCenterKeys.all }),
      ]),
  });
}
