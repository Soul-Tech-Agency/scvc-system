import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { routineRunKeys, type RoutineRunListParams } from "./keys";
import { toRoutineRun, toRoutineRunPage, type RoutineRun, type RoutineRunPage } from "./wire";

export type { RoutineRun, RoutineRunPage } from "./wire";

const MINE_PAGE_SIZE = 100;
const CONCLUDE_TIMEOUT_MS = 15_000;
const REREAD_TIMEOUT_MS = 3_000;

export async function fetchRoutineRuns(params: RoutineRunListParams, signal?: AbortSignal): Promise<RoutineRunPage> {
  return toRoutineRunPage(dataOf(await api.GET("/routine-runs", { params: { query: params }, signal })));
}

export async function fetchMyRoutineRuns(signal?: AbortSignal): Promise<RoutineRunPage> {
  return toRoutineRunPage(
    dataOf(await api.GET("/routine-runs/mine", { params: { query: { per_page: MINE_PAGE_SIZE } }, signal })),
  );
}

export async function fetchRoutineRun(id: string, signal?: AbortSignal): Promise<RoutineRun> {
  return toRoutineRun(dataOf(await api.GET("/routine-runs/{id}", { params: { path: { id } }, signal })).data);
}

export async function concludeRoutineRun(id: string, checkedItemIds: string[]): Promise<RoutineRun> {
  try {
    const result = await api.POST("/routine-runs/{id}/conclude", {
      params: { path: { id } },
      body: { checked_item_ids: checkedItemIds },
      signal: AbortSignal.timeout(CONCLUDE_TIMEOUT_MS),
    });
    return toRoutineRun(dataOf(result).data);
  } catch (error) {
    const now = await fetchRoutineRun(id, AbortSignal.timeout(REREAD_TIMEOUT_MS)).catch(() => null);
    if (now?.status === "done") return now;
    throw error;
  }
}

export function routineRunQueryOptions(id: string) {
  return queryOptions({
    queryKey: routineRunKeys.detail(id),
    queryFn: ({ signal }) => fetchRoutineRun(id, signal),
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}

export function useRoutineRun(id: string) {
  return useQuery(routineRunQueryOptions(id));
}

export function useRoutineRuns(params: RoutineRunListParams) {
  return useQuery({
    queryKey: routineRunKeys.list(params),
    queryFn: ({ signal }) => fetchRoutineRuns(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useMyRoutineRuns() {
  return useQuery({
    queryKey: routineRunKeys.mine(),
    queryFn: ({ signal }) => fetchMyRoutineRuns(signal),
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}

export function useConcludeRoutineRun(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (checkedItemIds: string[]) => concludeRoutineRun(id, checkedItemIds),
    onSuccess: (run) => queryClient.setQueryData(routineRunKeys.detail(id), run),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: routineRunKeys.all });
    },
  });
}
