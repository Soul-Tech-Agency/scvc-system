import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { sessionKeys } from "./keys";

export type Session = components["schemas"]["SessionData"];
export type SessionPage = components["schemas"]["SessionListBody"];

export const SESSIONS_PAGE_SIZE = 100;

export async function createSession(body: { contact: string; code: string }): Promise<Session> {
  return dataOf(await api.POST("/auth/sessions", { body })).data;
}

export async function listSessions(page: number, signal?: AbortSignal): Promise<SessionPage> {
  const result = await api.GET("/auth/sessions", {
    params: { query: { page, per_page: SESSIONS_PAGE_SIZE } },
    signal,
  });
  return dataOf(result);
}

export async function removeSession(id: string): Promise<Session> {
  return dataOf(await api.DELETE("/auth/sessions/{id}", { params: { path: { id } } })).data;
}

export async function removeAllSessions(): Promise<void> {
  await api.DELETE("/auth/sessions");
}

export function useCreateSession() {
  return useMutation({ mutationFn: createSession });
}

export function useSessions(page: number) {
  return useQuery({
    queryKey: sessionKeys.list(page),
    queryFn: ({ signal }) => listSessions(page, signal),
    placeholderData: keepPreviousData,
  });
}

export function useRemoveSession() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeSession,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: sessionKeys.all }),
  });
}

export function useRemoveAllSessions() {
  return useMutation({ mutationFn: removeAllSessions });
}
