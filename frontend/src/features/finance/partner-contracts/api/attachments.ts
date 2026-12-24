import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { COMPANY_HEADER, dataOf } from "@/lib/api/client";
import { uploadWithProgress, type UploadOptions } from "@/lib/api/upload";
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
  companyId?: string,
): Promise<PartnerContractAttachment> {
  return dataOf(
    await partnerApi.PATCH("/partner-contracts/{id}/attachments/{attachment_id}", {
      params: { path: { id: contractId, attachment_id: attachmentId } },
      body: { withdrawal_id: withdrawalId },
      headers: companyId ? { [COMPANY_HEADER]: companyId } : undefined,
    }),
  ).data;
}

export class LoadNotSetError extends Error {
  constructor(public readonly cause: unknown) {
    super("Nota enviada, mas a carga não foi definida. Use \"Mudar a carga\" na lista de notas.");
  }
}

export async function sendPartnerAttachment(
  contractId: string,
  file: File,
  options: { withdrawalId?: string | null } & Pick<UploadOptions, "onProgress" | "onUpload" | "signal" | "companyId"> = {},
): Promise<PartnerContractAttachment> {
  const { withdrawalId, ...upload } = options;
  const body = await uploadWithProgress<{ data: PartnerContractAttachment }>(
    `/partner-contracts/${contractId}/attachments`,
    file,
    {
      ...upload,
      fileName: file.name,
      staged: { purpose: "finance_partner_contract_attachment", target: { partner_contract_id: contractId } },
    },
  );
  if (!withdrawalId) return body.data;
  try {
    return await changeAttachmentLoad(contractId, body.data.id, withdrawalId, upload.companyId);
  } catch (error) {
    throw new LoadNotSetError(error);
  }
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
