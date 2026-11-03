import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { applicationKeys, plantingCostKeys } from "./farming-keys";
import { fieldKeys, propertyKeys } from "./fields";
import { plantingKeys, type Planting } from "./plantings";

export type RegisterPlantingBody = components["schemas"]["RegisterPlantingBody"];
export type UpdatePlantingBody = components["schemas"]["UpdatePlantingBody"];

export function invalidateFarming(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: fieldKeys.all }),
    queryClient.invalidateQueries({ queryKey: propertyKeys.all }),
    queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
    queryClient.invalidateQueries({ queryKey: plantingCostKeys.all }),
    queryClient.invalidateQueries({ queryKey: applicationKeys.lists() }),
  ]);
}

export function useFarmingMutation<TInput, TOutput>(mutationFn: (input: TInput) => Promise<TOutput>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => invalidateFarming(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRegisterPlanting() {
  return useFarmingMutation(
    async (body: RegisterPlantingBody): Promise<Planting> => dataOf(await api.POST("/plantings", { body })).data,
  );
}

export function useUpdatePlanting() {
  return useFarmingMutation(
    async ({ id, body }: { id: string; body: UpdatePlantingBody }): Promise<Planting> =>
      dataOf(await api.PATCH("/plantings/{id}", { params: { path: { id } }, body })).data,
  );
}

export function useRemovePlanting() {
  return useFarmingMutation(async (id: string): Promise<void> => {
    dataOf(await api.DELETE("/plantings/{id}", { params: { path: { id } } }));
  });
}
