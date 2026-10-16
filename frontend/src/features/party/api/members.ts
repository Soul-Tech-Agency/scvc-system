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
import type { components, operations } from "@/lib/api/schema";

export type Member = components["schemas"]["MemberDetailsData"];
export type MemberPage = components["schemas"]["MemberListBody"];
export type MemberRecord = components["schemas"]["MemberData"];
export type MemberRole = components["schemas"]["MemberRole"];
export type RegisterMemberBody = components["schemas"]["RegisterMemberBody"];
export type UpdateMemberBody = components["schemas"]["UpdateMemberBody"];
export type MemberListParams = NonNullable<operations["party_member_list"]["parameters"]["query"]>;

export const memberKeys = {
  all: ["members"] as const,
  lists: () => [...memberKeys.all, "list"] as const,
  list: (params: MemberListParams) => [...memberKeys.lists(), params] as const,
  details: () => [...memberKeys.all, "detail"] as const,
  detail: (id: string) => [...memberKeys.details(), id] as const,
};

export async function fetchMembers(
  params: MemberListParams,
  signal?: AbortSignal,
): Promise<MemberPage> {
  return dataOf(await api.GET("/members", { params: { query: params }, signal }));
}

export async function fetchMember(id: string, signal?: AbortSignal): Promise<Member> {
  return dataOf(await api.GET("/members/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerMember(body: RegisterMemberBody): Promise<MemberRecord> {
  return dataOf(await api.POST("/members", { body })).data;
}

export async function updateMember(id: string, body: UpdateMemberBody): Promise<MemberRecord> {
  return dataOf(await api.PATCH("/members/{id}", { params: { path: { id } }, body })).data;
}

export async function deleteMember(id: string): Promise<MemberRecord> {
  return dataOf(await api.DELETE("/members/{id}", { params: { path: { id } } })).data;
}

export function memberListQueryOptions(params: MemberListParams) {
  return queryOptions({
    queryKey: memberKeys.list(params),
    queryFn: ({ signal }) => fetchMembers(params, signal),
  });
}

export function memberQueryOptions(id: string) {
  return queryOptions({
    queryKey: memberKeys.detail(id),
    queryFn: ({ signal }) => fetchMember(id, signal),
  });
}

export function useMembers(params: MemberListParams, enabled = true) {
  return useQuery({ ...memberListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useMember(id: string, enabled = true) {
  return useQuery({ ...memberQueryOptions(id), enabled });
}

function refreshPermissionsOnForbidden(queryClient: QueryClient, error: unknown): void {
  if (isApiError(error) && error.status === 403) {
    void queryClient.invalidateQueries({ queryKey: companyKeys.all });
  }
}

export function useRegisterMember() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerMember,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: memberKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateMember(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateMemberBody) => updateMember(id, body),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: memberKeys.all }),
        queryClient.invalidateQueries({ queryKey: companyKeys.all }),
      ]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveMember() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: deleteMember,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: memberKeys.lists() }),
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      if (isApiError(error) && (error.status === 404 || error.status === 409)) {
        void queryClient.invalidateQueries({ queryKey: memberKeys.lists() });
      }
    },
  });
}
