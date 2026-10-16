import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import {
  discountAliasKeys,
  participantAliasKeys,
  productAliasKeys,
  scaleKeys,
  ticketKeys,
  weighingKeys,
  type ScaleListParams,
} from "./keys";

export type Scale = components["schemas"]["ScaleData"];
export type ScalePage = components["schemas"]["ScaleListBody"];
export type RegisterScaleBody = components["schemas"]["RegisterScaleBody"];
export type UpdateScaleBody = components["schemas"]["UpdateScaleBody"];

export const SCALES_PAGE_SIZE = 100;

export async function fetchScales(params: ScaleListParams, signal?: AbortSignal): Promise<ScalePage> {
  return dataOf(await api.GET("/scales", { params: { query: params }, signal }));
}

export async function fetchScale(id: string, signal?: AbortSignal): Promise<Scale> {
  return dataOf(await api.GET("/scales/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerScale(body: RegisterScaleBody): Promise<Scale> {
  return dataOf(await api.POST("/scales", { body })).data;
}

export async function updateScale(id: string, body: UpdateScaleBody): Promise<Scale> {
  return dataOf(await api.PATCH("/scales/{id}", { params: { path: { id } }, body })).data;
}

export async function removeScale(id: string): Promise<Scale> {
  return dataOf(await api.DELETE("/scales/{id}", { params: { path: { id } } })).data;
}

export function scaleListQueryOptions(params: ScaleListParams) {
  return queryOptions({
    queryKey: scaleKeys.list(params),
    queryFn: ({ signal }) => fetchScales(params, signal),
  });
}

export function scaleQueryOptions(id: string) {
  return queryOptions({
    queryKey: scaleKeys.detail(id),
    queryFn: ({ signal }) => fetchScale(id, signal),
  });
}

export function useScales(page = 1, { enabled = true } = {}) {
  return useQuery({
    ...scaleListQueryOptions({ page, per_page: SCALES_PAGE_SIZE }),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useScale(id: string) {
  return useQuery(scaleQueryOptions(id));
}

export function useRegisterScale() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerScale,
    onSuccess: (scale) => {
      queryClient.setQueryData(scaleKeys.detail(scale.id), scale);
      return queryClient.invalidateQueries({ queryKey: scaleKeys.lists() });
    },
  });
}

export function useUpdateScale(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateScaleBody) => updateScale(id, body),
    onSuccess: (scale) => {
      queryClient.setQueryData(scaleKeys.detail(id), scale);
      return queryClient.invalidateQueries({ queryKey: weighingKeys.all });
    },
  });
}

export function useRemoveScale() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeScale,
    onSuccess: () =>
      Promise.all(
        [scaleKeys, ticketKeys, participantAliasKeys, productAliasKeys, discountAliasKeys].map((keys) =>
          queryClient.invalidateQueries({ queryKey: keys.lists() }),
        ),
      ),
  });
}
