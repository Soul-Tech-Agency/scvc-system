import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { uploadWithProgress, type UploadOptions } from "@/lib/api/upload";
import type { components } from "@/lib/api/schema";
import { fileNameFromDisposition } from "@/lib/files";
import type { DownloadedFile } from "@/lib/records/invoices";

import { dataOf } from "@/lib/api/client";

import { payrollApi } from "./client";
import { runKeys } from "./keys";
import { invalidateOnConflict } from "../lib/conflict";
import { invalidateDerivedFigures } from "./derived";
import type {
  CorrectRunBody,
  DiffBody,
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
  return dataOf(await payrollApi.GET("/payroll/runs", { params: { query }, signal })) as RunListBody;
}

export function useRuns(query: RunListQuery, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: runKeys.list(query),
    queryFn: ({ signal }) => fetchRuns(query, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export async function reverseRun(id: string, body: ReverseRunBody): Promise<RunData> {
  return dataOf(await payrollApi.POST("/payroll/runs/{id}/reverse", { params: { path: { id } }, body })).data as RunData;
}

export function useReverseRun() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: ReverseRunBody }) => reverseRun(id, body),
    onSuccess: () => Promise.all([queryClient.invalidateQueries({ queryKey: runKeys.all }), invalidateDerivedFigures(queryClient)]),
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
  ) as RunDetailBody;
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
  return dataOf(await payrollApi.POST("/payroll/runs", { body })).data as RunData;
}

export async function correctRun(id: string, body: CorrectRunBody): Promise<RunData> {
  return dataOf(await payrollApi.POST("/payroll/runs/{id}/versions", { params: { path: { id } }, body })).data as RunData;
}

function useRunWrite<TVariables>(mutationFn: (variables: TVariables) => Promise<RunData>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => Promise.all([queryClient.invalidateQueries({ queryKey: runKeys.all }), invalidateDerivedFigures(queryClient)]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRecordRun() {
  return useRunWrite(recordRun);
}

export function useCorrectRun() {
  return useRunWrite(({ id, body }: { id: string; body: CorrectRunBody }) => correctRun(id, body));
}

export const RUN_PDF_FILE_NAME = "folha-do-contador.pdf";

export async function fetchRunDocument(id: string): Promise<DownloadedFile> {
  const result = await payrollApi.GET("/payroll/documents/{id}/file", { params: { path: { id } }, parseAs: "blob" });
  return {
    blob: dataOf(result),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")) ?? RUN_PDF_FILE_NAME,
  };
}

export async function fetchRunDiff(id: string, number: number, against: number, signal?: AbortSignal): Promise<DiffBody> {
  return dataOf(
    await payrollApi.GET("/payroll/runs/{id}/versions/{number}/diff", {
      params: { path: { id, number }, query: { against } },
      signal,
    }),
  );
}

export function useRunDiff(id: string, number: number, against: number | null) {
  return useQuery({
    queryKey: [...runKeys.details(), id, "diff", number, against] as const,
    queryFn: ({ signal }) => fetchRunDiff(id, number, against ?? number - 1, signal),
    enabled: against !== null,
  });
}

export type AttachedRunDocument = {
  document: components["schemas"]["RunDocumentData"];
  alreadyAttached: boolean;
};

export async function attachRunDocument(
  runId: string,
  file: File,
  options: Pick<UploadOptions, "onProgress" | "onUpload" | "signal" | "companyId"> = {},
): Promise<AttachedRunDocument> {
  let alreadyAttached = false;
  const body = await uploadWithProgress<components["schemas"]["RunDocumentBody"]>(`/payroll/runs/${runId}/documents`, file, {
    ...options,
    onStored: (status) => {
      alreadyAttached = status === 200;
    },
    fileName: file.name,
    staged: { purpose: "payroll_run_document", target: { run_id: runId } },
  });
  return { document: body.data, alreadyAttached };
}
