import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { isApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import {
  assistantConnectionKeys,
  assistantConnectionsQueryOptions,
  type AssistantConnection,
  type AssistantConnectionView,
} from "@/lib/assistant-connections";

export type AssistantAuthorization = components["schemas"]["AuthorizationData"];
export type AssistantAuthorizationCompany = components["schemas"]["AuthorizationCompany"];
export type ConsentBody = components["schemas"]["ConsentBody"];

export const READ_SCOPE = "read";
const MEMBERS_PAGE_SIZE = 100;

export const assistantKeys = {
  authorization: (id: string) => ["assistant-authorization", id] as const,
  memberNames: () => ["assistant-connections", "member-names"] as const,
};

export async function fetchAssistantAuthorization(
  id: string,
  signal?: AbortSignal,
): Promise<AssistantAuthorization> {
  const result = await api.GET("/auth/assistant/authorizations/{id}", {
    params: { path: { id } },
    signal,
  });
  return dataOf(result).data;
}

export async function consentAssistantAuthorization(id: string, body: ConsentBody): Promise<string> {
  const result = await api.POST("/auth/assistant/authorizations/{id}/consent", {
    params: { path: { id } },
    body,
  });
  return dataOf(result).data.redirect_to;
}

export async function denyAssistantAuthorization(id: string): Promise<string> {
  const result = await api.POST("/auth/assistant/authorizations/{id}/deny", {
    params: { path: { id } },
  });
  return dataOf(result).data.redirect_to;
}

export async function revokeAssistantConnection(id: string): Promise<AssistantConnection> {
  const result = await api.DELETE("/assistant-connections/{id}", { params: { path: { id } } });
  return dataOf(result).data;
}

export async function removeAssistantConnectionCompany(target: {
  id: string;
  rowId: string;
}): Promise<AssistantConnection> {
  const result = await api.DELETE("/assistant-connections/{id}/companies/{row_id}", {
    params: { path: { id: target.id, row_id: target.rowId } },
  });
  return dataOf(result).data;
}

export async function fetchMemberNames(signal?: AbortSignal): Promise<Map<string, string>> {
  const result = await api.GET("/members", {
    params: { query: { per_page: MEMBERS_PAGE_SIZE } },
    signal,
  });
  return new Map(dataOf(result).data.map((member) => [member.user_id, member.name]));
}

export function assistantAuthorizationQueryOptions(id: string) {
  return queryOptions({
    queryKey: assistantKeys.authorization(id),
    queryFn: ({ signal }) => fetchAssistantAuthorization(id, signal),
    staleTime: 0,
  });
}

export function useAssistantAuthorization(id: string) {
  return useQuery(assistantAuthorizationQueryOptions(id));
}

export function useConsentAssistant(id: string) {
  return useMutation({ mutationFn: (body: ConsentBody) => consentAssistantAuthorization(id, body) });
}

export function useDenyAssistant(id: string) {
  return useMutation({ mutationFn: () => denyAssistantAuthorization(id) });
}

export function useAssistantConnections(view: AssistantConnectionView) {
  return useQuery(assistantConnectionsQueryOptions(view));
}

export function useMemberNames(enabled: boolean) {
  return useQuery({
    queryKey: assistantKeys.memberNames(),
    queryFn: ({ signal }) => fetchMemberNames(signal),
    enabled,
  });
}

export function useRevokeAssistantConnection() {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: assistantConnectionKeys.all });
  return useMutation({
    mutationFn: revokeAssistantConnection,
    onSuccess: refresh,
    onError: (error) => {
      if (isApiError(error) && (error.status === 404 || error.status === 409)) void refresh();
    },
  });
}

export function useRemoveAssistantConnectionCompany() {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: assistantConnectionKeys.all });
  return useMutation({
    mutationFn: removeAssistantConnectionCompany,
    onSuccess: refresh,
    onError: (error) => {
      if (isApiError(error) && (error.status === 404 || error.status === 409)) void refresh();
    },
  });
}
