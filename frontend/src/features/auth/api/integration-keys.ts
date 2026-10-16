import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { companyKeys } from "@/lib/account/keys";
import { isApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { integrationKeyScopeKeys } from "@/lib/integration-key-keys";
import { permissionCatalogKeys } from "@/lib/permission-catalog";

import { integrationKeyKeys } from "./keys";

export type IntegrationKey = components["schemas"]["IntegrationKeyData"];
export type IntegrationKeyPage = components["schemas"]["IntegrationKeyListBody"];
export type NewIntegrationKey = components["schemas"]["NewIntegrationKeyBody"];
export type RegisterIntegrationKeyBody = components["schemas"]["RegisterIntegrationKeyBody"];
export type UpdateIntegrationKeyBody = components["schemas"]["UpdateIntegrationKeyBody"];

export const INTEGRATION_KEYS_PAGE_SIZE = 100;

export async function listIntegrationKeys(
  page: number,
  signal?: AbortSignal,
): Promise<IntegrationKeyPage> {
  const result = await api.GET("/integration-keys", {
    params: { query: { page, per_page: INTEGRATION_KEYS_PAGE_SIZE } },
    signal,
  });
  return dataOf(result);
}

export async function fetchIntegrationKey(id: string, signal?: AbortSignal): Promise<IntegrationKey> {
  return dataOf(await api.GET("/integration-keys/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerIntegrationKey(
  body: RegisterIntegrationKeyBody,
): Promise<NewIntegrationKey> {
  return dataOf(await api.POST("/integration-keys", { body }));
}

export async function updateIntegrationKey(
  id: string,
  body: UpdateIntegrationKeyBody,
): Promise<IntegrationKey> {
  return dataOf(await api.PATCH("/integration-keys/{id}", { params: { path: { id } }, body })).data;
}

export async function revokeIntegrationKey(id: string): Promise<IntegrationKey> {
  return dataOf(await api.DELETE("/integration-keys/{id}", { params: { path: { id } } })).data;
}

export function integrationKeyQueryOptions(id: string) {
  return queryOptions({
    queryKey: integrationKeyKeys.detail(id),
    queryFn: ({ signal }) => fetchIntegrationKey(id, signal),
  });
}

export function useIntegrationKeys(page: number) {
  return useQuery({
    queryKey: integrationKeyKeys.list(page),
    queryFn: ({ signal }) => listIntegrationKeys(page, signal),
    placeholderData: keepPreviousData,
  });
}

export function useIntegrationKey(id: string) {
  return useQuery(integrationKeyQueryOptions(id));
}

function refreshPermissionsOnForbidden(queryClient: QueryClient, error: unknown): void {
  if (isApiError(error) && error.status === 403) {
    void queryClient.invalidateQueries({ queryKey: companyKeys.all });
    void queryClient.invalidateQueries({ queryKey: permissionCatalogKeys.all });
  }
}

export type RegisterIntegrationKeyVariables = {
  body: RegisterIntegrationKeyBody;
  onKey: (key: string, integrationKey: IntegrationKey) => void;
};

export function useRegisterIntegrationKey() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ body, onKey }: RegisterIntegrationKeyVariables): Promise<IntegrationKey> => {
      const { data, key } = await registerIntegrationKey(body);
      onKey(key, data);
      return data;
    },
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: integrationKeyKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: integrationKeyScopeKeys.names() }),
      ]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateIntegrationKey(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateIntegrationKeyBody) => updateIntegrationKey(id, body),
    onSuccess: (key, body) => {
      queryClient.setQueryData(integrationKeyKeys.detail(id), key);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: integrationKeyKeys.lists() }),
        body.name
          ? queryClient.invalidateQueries({ queryKey: integrationKeyScopeKeys.names() })
          : undefined,
      ]);
    },
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      if (isApiError(error) && (error.status === 404 || error.status === 409)) {
        void queryClient.invalidateQueries({ queryKey: integrationKeyKeys.lists() });
        void queryClient.invalidateQueries({ queryKey: integrationKeyScopeKeys.names() });
      }
    },
  });
}

export function useRevokeIntegrationKey() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: revokeIntegrationKey,
    onSuccess: (_key, id) =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: integrationKeyKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: integrationKeyScopeKeys.names() }),
        queryClient.invalidateQueries({
          queryKey: integrationKeyKeys.detail(id),
          refetchType: "none",
        }),
      ]),
    onError: (error, id) => {
      refreshPermissionsOnForbidden(queryClient, error);
      if (isApiError(error) && (error.status === 404 || error.status === 409)) {
        void queryClient.invalidateQueries({ queryKey: integrationKeyKeys.lists() });
        void queryClient.invalidateQueries({ queryKey: integrationKeyScopeKeys.names() });
        void queryClient.invalidateQueries({
          queryKey: integrationKeyKeys.detail(id),
          refetchType: "none",
        });
      }
    },
  });
}
