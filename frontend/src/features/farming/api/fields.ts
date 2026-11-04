import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import {
  FILTER_PAGE_SIZE,
  fieldKeys,
  fieldOptionsQueryOptions,
  propertyKeys,
  type Field,
  type FieldListParams,
  type Property,
  type PropertyListParams,
} from "@/lib/records/fields";
import { useFarmingMutation } from "@/lib/records/planting-mutations";

export {
  FILTER_PAGE_SIZE,
  fieldKeys,
  fieldOptionsQueryOptions,
  propertyKeys,
  type Field,
  type FieldListParams,
  type Property,
  type PropertyListParams,
};
export {
  useRegisterPlanting,
  useRemovePlanting,
  useUpdatePlanting,
  type RegisterPlantingBody,
  type UpdatePlantingBody,
} from "@/lib/records/planting-mutations";

export type RegisterFieldBody = components["schemas"]["RegisterFieldBody"];
export type UpdateFieldBody = components["schemas"]["UpdateFieldBody"];

export function fieldListQueryOptions(params: FieldListParams) {
  return queryOptions({
    queryKey: fieldKeys.list(params),
    queryFn: async ({ signal }) => dataOf(await api.GET("/fields", { params: { query: params }, signal })),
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
