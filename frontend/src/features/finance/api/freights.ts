import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { categoryReportKeys, freightKeys, titleKeys, type FreightListParams } from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type Freight = components["schemas"]["FreightData"];
export type FreightPage = components["schemas"]["FreightListBody"];
export type RegisterFreightBody = components["schemas"]["RegisterFreightBody"];
export type UpdateFreightBody = components["schemas"]["UpdateFreightBody"];
export type FreightPaymentBody = components["schemas"]["FreightPaymentBody"];

export async function fetchFreights(
  params: FreightListParams,
  signal?: AbortSignal,
): Promise<FreightPage> {
  return dataOf(await api.GET("/freights", { params: { query: params }, signal }));
}

export async function fetchFreight(id: string, signal?: AbortSignal): Promise<Freight> {
  return dataOf(await api.GET("/freights/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerFreight(body: RegisterFreightBody): Promise<Freight> {
  return dataOf(await api.POST("/freights", { body })).data;
}

export async function updateFreight(id: string, body: UpdateFreightBody): Promise<Freight> {
  return dataOf(await api.PATCH("/freights/{id}", { params: { path: { id } }, body })).data;
}

export async function removeFreight(id: string): Promise<Freight> {
  return dataOf(await api.DELETE("/freights/{id}", { params: { path: { id } } })).data;
}

export function freightListQueryOptions(params: FreightListParams) {
  return queryOptions({
    queryKey: freightKeys.list(params),
    queryFn: ({ signal }) => fetchFreights(params, signal),
  });
}

export function freightQueryOptions(id: string) {
  return queryOptions({
    queryKey: freightKeys.detail(id),
    queryFn: ({ signal }) => fetchFreight(id, signal),
  });
}

export function useFreights(params: FreightListParams) {
  return useQuery({ ...freightListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useFreight(id: string) {
  return useQuery(freightQueryOptions(id));
}

function refreshPayables(queryClient: QueryClient, freights: readonly unknown[]) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: freights }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
  ]);
}

export function useRegisterFreight() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerFreight,
    onSuccess: () => refreshPayables(queryClient, freightKeys.lists()),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateFreight(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateFreightBody) => updateFreight(id, body),
    onSuccess: (freight) => {
      queryClient.setQueryData(freightKeys.detail(id), freight);
      return refreshPayables(queryClient, freightKeys.lists());
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveFreight() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeFreight,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshPayables(queryClient, freightKeys.lists()),
  });
}
