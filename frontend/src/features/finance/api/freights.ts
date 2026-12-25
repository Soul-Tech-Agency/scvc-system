import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { freightKeys, titleKeys, type FreightListParams } from "./keys";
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

export const REGISTER_FREIGHT_PATH = "/freights";

export async function registerFreight(
  body: RegisterFreightBody,
  key: string,
  companyId?: string,
): Promise<{ freight: Freight; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_FREIGHT_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { freight: dataOf(result).data, alreadySaved: result.response.status === 200 };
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
  ]);
}

export function useRegisterFreight() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_FREIGHT_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterFreightBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerFreight(body, key, companyId), answerLost)),
    onSuccess: () => refreshPayables(queryClient, freightKeys.lists()),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshPayables(queryClient, freightKeys.lists());
      return refreshPermissionsOnForbidden(queryClient, error);
    },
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
