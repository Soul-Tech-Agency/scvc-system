import { useMutation, useQueryClient } from "@tanstack/react-query";

import { networkError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import type { InPartsOptions } from "@/lib/api/chunked-upload";
import type { components } from "@/lib/api/schema";
import { uploadWithProgress } from "@/lib/api/upload";
import { fileNameFromDisposition } from "@/lib/files";

import { tasksKeys } from "./keys";

export type Attachment = components["schemas"]["AttachmentData"];

export async function sendAttachment(
  observationId: string,
  file: File,
  options: InPartsOptions,
): Promise<Attachment> {
  const path = `/observations/${observationId}/attachments`;
  const { data } = await uploadWithProgress<components["schemas"]["AttachmentBody"]>(path, file, {
    ...options,
    staged: { purpose: "tasks_observation_attachment", target: { observation_id: observationId } },
  });
  return data;
}

export async function fetchPhoto(
  observationId: string,
  id: string,
  { preview = false, signal }: { preview?: boolean; signal: AbortSignal },
): Promise<Blob> {
  const options = { params: { path: { id: observationId, attachment_id: id } }, parseAs: "blob" as const, signal };
  return dataOf(
    preview
      ? await api.GET("/observations/{id}/attachments/{attachment_id}/preview", options)
      : await api.GET("/observations/{id}/attachments/{attachment_id}", options),
  );
}

export async function fetchVideo(
  observationId: string,
  video: Attachment,
  signal: AbortSignal,
  onProgress: (percent: number) => void,
): Promise<{ blob: Blob; fileName: string | null }> {
  const { data, response } = await api.GET("/observations/{id}/attachments/{attachment_id}", {
    params: { path: { id: observationId, attachment_id: video.id } },
    parseAs: "stream" as const,
    signal,
  });
  const reader = data?.getReader();
  const chunks: BlobPart[] = [];
  let received = 0;
  try {
    let read = await reader?.read();
    while (read?.value) {
      chunks.push(read.value);
      received += read.value.byteLength;
      onProgress(Math.min(100, Math.floor((received / video.size_bytes) * 100)));
      read = await reader?.read();
    }
  } catch {
    throw networkError();
  }
  return {
    blob: new Blob(chunks, { type: video.content_type }),
    fileName: fileNameFromDisposition(response.headers.get("Content-Disposition")),
  };
}

export function useRemoveAttachment(observationId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) =>
      api.DELETE("/observations/{id}/attachments/{attachment_id}", {
        params: { path: { id: observationId, attachment_id: id } },
      }),
    onSettled: () => queryClient.invalidateQueries({ queryKey: tasksKeys.all }),
  });
}
