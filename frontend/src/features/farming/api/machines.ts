import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { machineKeys, type MachineListParams } from "./keys";

export type Machine = components["schemas"]["MachineData"];
export type RegisterMachineBody = components["schemas"]["RegisterMachineBody"];
export type UpdateMachineBody = components["schemas"]["UpdateMachineBody"];

export function useMachines(params: MachineListParams, enabled = true) {
  return useQuery({
    queryKey: machineKeys.list(params),
    queryFn: async ({ signal }) => dataOf(await api.GET("/machines", { params: { query: params }, signal })),
    placeholderData: keepPreviousData,
    enabled,
  });
}

function useMachineMutation<TInput>(mutationFn: (input: TInput) => Promise<Machine>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: machineKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRegisterMachine() {
  return useMachineMutation(
    async (body: RegisterMachineBody): Promise<Machine> => dataOf(await api.POST("/machines", { body })).data,
  );
}

export function useUpdateMachine() {
  return useMachineMutation(
    async ({ id, body }: { id: string; body: UpdateMachineBody }): Promise<Machine> =>
      dataOf(await api.PATCH("/machines/{id}", { params: { path: { id } }, body })).data,
  );
}
