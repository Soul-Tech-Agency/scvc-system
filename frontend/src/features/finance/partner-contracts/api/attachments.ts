import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { dataOf } from "@/lib/api/client";
import { uploadWithProgress, type UploadProgress } from "@/lib/api/upload";
import { fileNameFromDisposition } from "@/lib/files";

import { partnerApi } from "./client";
import { partnerContractKeys } from "./keys";
import type { PartnerContractAttachment } from "./types";

export const PARTNER_NOTES_LIMIT = 10;

export type DownloadedFile = { blob: Blob; fileName: string | null };

export async function fetchPartnerAttachmentFile(
  contractId: string,
  attachmentId: string,
  { preview = false, signal }: { preview?: boolean; signal?: AbortSignal } = {},
): Promise<DownloadedFile> {
  const options = { params: { path: { id: contractId, attachment_id: attachmentId } }, parseAs: "blob" as const, signal };
  const result = preview
    ? await partnerApi.GET("/partner-contracts/{id}/attachments/{attachment_id}/preview", options)
    : await partnerApi.GET("/partner-contracts/{id}/attachments/{attachment_id}", options);
  return {
    blob: dataOf(result as { data?: Blob }),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")),
  };
}

export async function changeAttachmentLoad(
  contractId: string,
  attachmentId: string,
  withdrawalId: string | null,
): Promise<PartnerContractAttachment> {
  return dataOf(
    await partnerApi.PATCH("/partner-contracts/{id}/attachments/{attachment_id}", {
      params: { path: { id: contractId, attachment_id: attachmentId } },
      body: { withdrawal_id: withdrawalId },
    }),
  ).data;
}

/** The upload helper only sends `file`, so the load is set with a PATCH right after. */
export async function sendPartnerAttachment(
  contractId: string,
  file: Blob,
  options: { withdrawalId?: string | null; onProgress?: (progress: UploadProgress) => void; signal?: AbortSignal } = {},
): Promise<PartnerContractAttachment> {
  const { withdrawalId, ...upload } = options;
  const body = await uploadWithProgress<{ data: PartnerContractAttachment }>(
    `/partner-contracts/${contractId}/attachments`,
    file,
    upload,
  );
  if (!withdrawalId) return body.data;
  return changeAttachmentLoad(contractId, body.data.id, withdrawalId);
}

export function refreshAfterNoteChange(queryClient: QueryClient, contractId: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: partnerContractKeys.detail(contractId) }),
    queryClient.invalidateQueries({ queryKey: partnerContractKeys.lists() }),
  ]);
}

export function useRemovePartnerAttachment(contractId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (attachmentId: string) => {
      await partnerApi.DELETE("/partner-contracts/{id}/attachments/{attachment_id}", {
        params: { path: { id: contractId, attachment_id: attachmentId } },
      });
    },
    onSuccess: () => refreshAfterNoteChange(queryClient, contractId),
  });
}

export function useChangeAttachmentLoad(contractId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ attachmentId, withdrawalId }: { attachmentId: string; withdrawalId: string | null }) =>
      changeAttachmentLoad(contractId, attachmentId, withdrawalId),
    onSuccess: () => refreshAfterNoteChange(queryClient, contractId),
  });
}
