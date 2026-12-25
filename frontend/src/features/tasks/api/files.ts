import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { COMPANY_HEADER, api, dataOf } from "@/lib/api/client";
import { sendInParts, type InPartsOptions } from "@/lib/api/chunked-upload";
import type { components } from "@/lib/api/schema";
import { fileNameFromDisposition } from "@/lib/files";

import { taskKeys } from "./keys";
import { responsibleSchema, type Responsible } from "./people";

type TaskFileData = components["schemas"]["TaskFileData"];

export type TaskFile = Omit<TaskFileData, "uploaded_by"> & { uploaded_by: Responsible };

async function fetchTaskFiles(taskId: string, signal: AbortSignal): Promise<TaskFile[]> {
  const { data } = dataOf(await api.GET("/tasks/{id}/files", { params: { path: { id: taskId } }, signal }));
  return data.map((file) => ({ ...file, uploaded_by: responsibleSchema.parse(file.uploaded_by) }));
}

export function sendTaskFile(taskId: string, file: File, options: InPartsOptions): Promise<{ alreadyThere: boolean }> {
  return sendInParts(file, { purpose: "tasks_task_file", target: { task_id: taskId } }, options, async (uploadId) => {
    const result = await api.POST("/tasks/{id}/files", {
      params: { path: { id: taskId } },
      body: { upload_id: uploadId, file_name: file.name },
      headers: options.companyId ? { [COMPANY_HEADER]: options.companyId } : undefined,
      signal: options.signal,
    });
    dataOf(result);
    return { alreadyThere: result.response.status === 200 };
  });
}

export async function fetchTaskFile(
  taskId: string,
  fileId: string,
  { preview = false, signal }: { preview?: boolean; signal?: AbortSignal } = {},
): Promise<{ blob: Blob; fileName: string | null }> {
  const options = { params: { path: { id: taskId, file_id: fileId } }, parseAs: "blob" as const, signal };
  const result = preview
    ? await api.GET("/tasks/{id}/files/{file_id}/preview", options)
    : await api.GET("/tasks/{id}/files/{file_id}", options);
  return {
    blob: dataOf(result),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")),
  };
}

export function refreshTaskFiles(queryClient: QueryClient, taskId: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: taskKeys.files(taskId) }),
    queryClient.invalidateQueries({ queryKey: taskKeys.timeline(taskId) }),
  ]);
}

export async function rereadTaskFiles(queryClient: QueryClient, taskId: string): Promise<TaskFile[]> {
  await refreshTaskFiles(queryClient, taskId);
  return queryClient.getQueryData<TaskFile[]>(taskKeys.files(taskId)) ?? [];
}

export function useTaskFiles(taskId: string) {
  return useQuery({
    queryKey: taskKeys.files(taskId),
    queryFn: ({ signal }) => fetchTaskFiles(taskId, signal),
  });
}

export function useTaskFilePreview(taskId: string, file: TaskFile) {
  return useQuery({
    queryKey: taskKeys.filePreview(taskId, file.id),
    queryFn: async ({ signal }) => (await fetchTaskFile(taskId, file.id, { preview: true, signal })).blob,
    enabled: file.kind === "photo",
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
}

export function useRemoveTaskFile(taskId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (fileId: string) => {
      await api.DELETE("/tasks/{id}/files/{file_id}", { params: { path: { id: taskId, file_id: fileId } } });
    },
    onSettled: () => refreshTaskFiles(queryClient, taskId),
  });
}
