import { useMutation, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";
import { singleUpload, uploadWithProgress } from "@/lib/api/upload";
import { fileNameFromDisposition } from "@/lib/files";
import type { DownloadedFile } from "@/lib/records/invoices";

import { payrollApi } from "./client";
import { invalidateDerivedFigures } from "./derived";
import { runKeys } from "./keys";
import type { CommitImportBody, RunData, RunType, ValidatedImportBody } from "./types";

export const TEMPLATE_FILE_NAME = "modelo-folha.csv";

export type ValidateImportInput = {
  file: File;
  competence: string;
  runType: RunType;
  columns: Record<string, string> | null;
};

export async function fetchImportTemplate(): Promise<DownloadedFile> {
  const result = await payrollApi.GET("/payroll/import-template", {
    params: { query: { format: "csv" } },
    parseAs: "blob",
  });
  return {
    blob: dataOf(result),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")) ?? TEMPLATE_FILE_NAME,
  };
}

export async function validateImport({ file, competence, runType, columns }: ValidateImportInput): Promise<ValidatedImportBody> {
  const parts: [string, string][] = [
    ["competence", competence],
    ["run_type", runType],
    ...(columns ? ([["columns", JSON.stringify(columns)]] as [string, string][]) : []),
  ];
  return singleUpload(uploadWithProgress<ValidatedImportBody>("/payroll/imports", file, { fileName: file.name, parts }));
}

export async function commitImport(id: string, body: CommitImportBody): Promise<RunData> {
  return dataOf(await payrollApi.POST("/payroll/imports/{id}/commit", { params: { path: { id } }, body })).data as RunData;
}

export function useValidateImport() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: validateImport,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useCommitImport() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: CommitImportBody }) => commitImport(id, body),
    onSuccess: () => Promise.all([queryClient.invalidateQueries({ queryKey: runKeys.all }), invalidateDerivedFigures(queryClient)]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
