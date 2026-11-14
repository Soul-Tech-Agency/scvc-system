import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

import { dataOf } from "@/lib/api/client";

import { payrollApi } from "./client";
import { runKeys } from "./keys";
import { invalidateOnConflict } from "../lib/conflict";
import type {
  CorrectRunBody,
  DraftEmployeeData,
  RecordRunBody,
  ReverseRunBody,
  RunData,
  RunDetailBody,
  RunListBody,
  RunListQuery,
  RunSummaryData,
  RunType,
} from "./types";

export type RunSummary = RunSummaryData;

export async function fetchRuns(query: RunListQuery, signal?: AbortSignal): Promise<RunListBody> {
  return dataOf(await payrollApi.GET("/payroll/runs", { params: { query }, signal }));
}

export function useRuns(query: RunListQuery) {
  return useQuery({
    queryKey: runKeys.list(query),
    queryFn: ({ signal }) => fetchRuns(query, signal),
    placeholderData: keepPreviousData,
  });
}

export async function reverseRun(id: string, body: ReverseRunBody): Promise<RunData> {
  return dataOf(await payrollApi.POST("/payroll/runs/{id}/reverse", { params: { path: { id } }, body })).data;
}

export function useReverseRun() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: ReverseRunBody }) => reverseRun(id, body),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: runKeys.all }),
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      invalidateOnConflict(queryClient, error, runKeys.all);
    },
  });
}

export async function fetchRun(id: string, version: number | null, signal?: AbortSignal): Promise<RunDetailBody> {
  return dataOf(
    await payrollApi.GET("/payroll/runs/{id}", {
      params: { path: { id }, query: version === null ? {} : { version } },
      signal,
    }),
  );
}

export function useRun(id: string | null, version: number | null = null) {
  return useQuery({
    queryKey: runKeys.detail(id ?? "", version),
    queryFn: ({ signal }) => fetchRun(id ?? "", version, signal),
    enabled: id !== null,
  });
}

export async function fetchDraftDefaults(
  competence: string,
  runType: RunType,
  signal?: AbortSignal,
): Promise<DraftEmployeeData[]> {
  return dataOf(
    await payrollApi.GET("/payroll/runs/draft-defaults", { params: { query: { competence, run_type: runType } }, signal }),
  ).data;
}

export function useDraftDefaults(competence: string | null, runType: RunType) {
  return useQuery({
    queryKey: runKeys.draft(competence ?? "", runType),
    queryFn: ({ signal }) => fetchDraftDefaults(competence ?? "", runType, signal),
    enabled: competence !== null,
    staleTime: 60_000,
  });
}

export async function recordRun(body: RecordRunBody): Promise<RunData> {
  return dataOf(await payrollApi.POST("/payroll/runs", { body })).data;
}

export async function correctRun(id: string, body: CorrectRunBody): Promise<RunData> {
  return dataOf(await payrollApi.POST("/payroll/runs/{id}/versions", { params: { path: { id } }, body })).data;
}

function useRunWrite<TVariables>(mutationFn: (variables: TVariables) => Promise<RunData>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: runKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRecordRun() {
  return useRunWrite(recordRun);
}

export function useCorrectRun() {
  return useRunWrite(({ id, body }: { id: string; body: CorrectRunBody }) => correctRun(id, body));
}
