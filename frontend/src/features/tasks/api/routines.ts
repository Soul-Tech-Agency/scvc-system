import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { routineKeys, tasksKeys, type RoutineListParams } from "./keys";
import { toRoutine, toRoutinePage, type Routine, type RoutinePage } from "./wire";

export type { Routine, RoutinePage } from "./wire";
export type RegisterRoutineBody = components["schemas"]["RegisterRoutineBody"];
export type UpdateRoutineBody = components["schemas"]["UpdateRoutineBody"];

export const REGISTER_ROUTINE_PATH = "/routines";

export async function fetchRoutines(params: RoutineListParams, signal?: AbortSignal): Promise<RoutinePage> {
  return toRoutinePage(dataOf(await api.GET("/routines", { params: { query: params }, signal })));
}

export async function fetchRoutine(id: string, signal?: AbortSignal): Promise<Routine> {
  return toRoutine(dataOf(await api.GET("/routines/{id}", { params: { path: { id } }, signal })).data);
}

export async function registerRoutine(
  body: RegisterRoutineBody,
  key: string,
  companyId?: string,
): Promise<{ routine: Routine; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_ROUTINE_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { routine: toRoutine(dataOf(result).data), alreadySaved: result.response.status === 200 };
}

export async function updateRoutine(id: string, body: UpdateRoutineBody): Promise<Routine> {
  return toRoutine(dataOf(await api.PATCH("/routines/{id}", { params: { path: { id } }, body })).data);
}

export async function removeRoutine(id: string): Promise<void> {
  dataOf(await api.DELETE("/routines/{id}", { params: { path: { id } } }));
}

export function routineQueryOptions(id: string) {
  return queryOptions({
    queryKey: routineKeys.detail(id),
    queryFn: ({ signal }) => fetchRoutine(id, signal),
  });
}

export function useRoutines(params: RoutineListParams) {
  return useQuery({
    queryKey: routineKeys.list(params),
    queryFn: ({ signal }) => fetchRoutines(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useRoutine(id: string) {
  return useQuery(routineQueryOptions(id));
}

export function useRegisterRoutine() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_ROUTINE_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterRoutineBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerRoutine(body, key, companyId), answerLost)),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: tasksKeys.all }),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}

export function useUpdateRoutine(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateRoutineBody) => updateRoutine(id, body),
    onSuccess: (routine) => {
      queryClient.setQueryData(routineKeys.detail(id), routine);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}

export function useRemoveRoutine() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeRoutine,
    onSettled: () => queryClient.invalidateQueries({ queryKey: tasksKeys.all }),
  });
}
