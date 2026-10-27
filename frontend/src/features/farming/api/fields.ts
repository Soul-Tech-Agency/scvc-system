import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { plantingKeys, type Planting } from "@/lib/records/plantings";

import { applicationKeys, plantingCostKeys } from "./keys";

export type Field = components["schemas"]["FieldData"];
export type Property = components["schemas"]["PropertyData"];
export type FieldListParams = NonNullable<operations["farming_field_list"]["parameters"]["query"]>;
export type PropertyListParams = NonNullable<operations["farming_property_list"]["parameters"]["query"]>;
export type RegisterFieldBody = components["schemas"]["RegisterFieldBody"];
export type UpdateFieldBody = components["schemas"]["UpdateFieldBody"];
export type RegisterPlantingBody = components["schemas"]["RegisterPlantingBody"];
export type UpdatePlantingBody = components["schemas"]["UpdatePlantingBody"];

export const FILTER_PAGE_SIZE = 100;

export const fieldKeys = {
  all: ["fields"] as const,
  lists: () => [...fieldKeys.all, "list"] as const,
  list: (params: FieldListParams) => [...fieldKeys.lists(), params] as const,
  options: () => [...fieldKeys.all, "options"] as const,
  detail: (id: string) => [...fieldKeys.all, "detail", id] as const,
};

export const propertyKeys = {
  all: ["properties"] as const,
  lists: () => [...propertyKeys.all, "list"] as const,
  list: (params: PropertyListParams) => [...propertyKeys.lists(), params] as const,
  options: () => [...propertyKeys.all, "options"] as const,
};

export function fieldListQueryOptions(params: FieldListParams) {
  return queryOptions({
    queryKey: fieldKeys.list(params),
    queryFn: async ({ signal }) => dataOf(await api.GET("/fields", { params: { query: params }, signal })),
  });
}

export function fieldOptionsQueryOptions() {
  return queryOptions({
    queryKey: fieldKeys.options(),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/fields", { params: { query: { per_page: FILTER_PAGE_SIZE } }, signal })),
  });
}

export function fieldQueryOptions(id: string) {
  return queryOptions({
    queryKey: fieldKeys.detail(id),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/fields/{id}", { params: { path: { id } }, signal })).data,
  });
}

export function propertyListQueryOptions(params: PropertyListParams) {
  return queryOptions({
    queryKey: propertyKeys.list(params),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/properties", { params: { query: params }, signal })),
  });
}

export function propertyOptionsQueryOptions() {
  return queryOptions({
    queryKey: propertyKeys.options(),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/properties", { params: { query: { per_page: FILTER_PAGE_SIZE } }, signal })),
  });
}

export function useFieldOptions(enabled: boolean) {
  return useQuery({ ...fieldOptionsQueryOptions(), enabled });
}

export function usePropertyOptions(enabled: boolean) {
  return useQuery({ ...propertyOptionsQueryOptions(), enabled });
}

export function useFields(params: FieldListParams) {
  return useQuery({ ...fieldListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useProperties(params: PropertyListParams) {
  return useQuery({ ...propertyListQueryOptions(params), placeholderData: keepPreviousData });
}

function invalidateFarming(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: fieldKeys.all }),
    queryClient.invalidateQueries({ queryKey: propertyKeys.all }),
    queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
    queryClient.invalidateQueries({ queryKey: plantingCostKeys.all }),
    queryClient.invalidateQueries({ queryKey: applicationKeys.lists() }),
  ]);
}

function useFarmingMutation<TInput, TOutput>(mutationFn: (input: TInput) => Promise<TOutput>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => invalidateFarming(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRegisterField() {
  return useFarmingMutation(
    async (body: RegisterFieldBody): Promise<Field> => dataOf(await api.POST("/fields", { body })).data,
  );
}

export function useUpdateField() {
  return useFarmingMutation(
    async ({ id, body }: { id: string; body: UpdateFieldBody }): Promise<Field> =>
      dataOf(await api.PATCH("/fields/{id}", { params: { path: { id } }, body })).data,
  );
}

export function useRemoveField() {
  return useFarmingMutation(async (id: string): Promise<void> => {
    dataOf(await api.DELETE("/fields/{id}", { params: { path: { id } } }));
  });
}

export function useRegisterProperty() {
  return useFarmingMutation(
    async (name: string): Promise<Property> => dataOf(await api.POST("/properties", { body: { name } })).data,
  );
}

export function useRenameProperty() {
  return useFarmingMutation(
    async ({ id, name }: { id: string; name: string }): Promise<Property> =>
      dataOf(await api.PATCH("/properties/{id}", { params: { path: { id } }, body: { name } })).data,
  );
}

export function useRemoveProperty() {
  return useFarmingMutation(async (id: string): Promise<void> => {
    dataOf(await api.DELETE("/properties/{id}", { params: { path: { id } } }));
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
