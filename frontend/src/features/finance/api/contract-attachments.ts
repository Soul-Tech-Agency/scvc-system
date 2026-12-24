import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { uploadWithProgress, type UploadOptions } from "@/lib/api/upload";
import { fileNameFromDisposition } from "@/lib/files";

import type { ContractAttachment } from "./contract-attachments-contract";
import { contractKeys } from "./keys";

export type DownloadedAttachment = { blob: Blob; fileName: string | null };

export async function fetchAttachmentFile(
  contractId: string,
  attachmentId: string,
  { preview = false, signal }: { preview?: boolean; signal?: AbortSignal } = {},
): Promise<DownloadedAttachment> {
  const options = {
    params: { path: { id: contractId, attachment_id: attachmentId } },
    parseAs: "blob" as const,
    signal,
  };
  const result = preview
    ? await api.GET("/contracts/{id}/attachments/{attachment_id}/preview", options)
    : await api.GET("/contracts/{id}/attachments/{attachment_id}", options);
  return {
    blob: dataOf(result),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")),
  };
}

export async function sendContractAttachment(
  contractId: string,
  file: File,
  options: Pick<UploadOptions, "onProgress" | "onUpload" | "signal" | "companyId"> = {},
): Promise<ContractAttachment> {
  const body = await uploadWithProgress<components["schemas"]["ContractAttachmentBody"]>(`/contracts/${contractId}/attachments`, file, {
    ...options,
    fileName: file.name,
    staged: { purpose: "finance_contract_attachment", target: { contract_id: contractId } },
  });
  return body.data;
}

export async function removeContractAttachment(contractId: string, attachmentId: string): Promise<void> {
  await api.DELETE("/contracts/{id}/attachments/{attachment_id}", {
    params: { path: { id: contractId, attachment_id: attachmentId } },
  });
}

export function useRemoveContractAttachment(contractId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (attachmentId: string) => removeContractAttachment(contractId, attachmentId),
    onSuccess: () => refreshAfterAttachmentChange(queryClient, contractId),
  });
}

type Client = ReturnType<typeof useQueryClient>;

export function refreshAfterAttachmentChange(queryClient: Client, contractId: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: contractKeys.detail(contractId) }),
    queryClient.invalidateQueries({ queryKey: contractKeys.lists() }),
  ]);
}
