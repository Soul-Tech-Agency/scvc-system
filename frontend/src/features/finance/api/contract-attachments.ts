import { useMutation, useQueryClient } from "@tanstack/react-query";

import { apiErrorFromResponse, networkError } from "@/lib/api/api-error";
import { COMPANY_HEADER, apiUrl } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { uploadWithProgress, type UploadProgress } from "@/lib/api/upload";
import { getActiveCompanyId } from "@/lib/active-company";
import { fileNameFromDisposition } from "@/lib/files";

import type { ContractAttachment } from "./contract-attachments-contract";
import { contractKeys } from "./keys";

function attachmentPath(contractId: string, attachmentId: string): string {
  return `/contracts/${contractId}/attachments/${attachmentId}`;
}

async function request(path: string, init: RequestInit): Promise<Response> {
  const headers = new Headers();
  const company = getActiveCompanyId();
  if (company) headers.set(COMPANY_HEADER, company);
  let response: Response;
  try {
    response = await fetch(apiUrl(path), { ...init, headers, credentials: "include" });
  } catch (error) {
    if (error instanceof DOMException && error.name === "AbortError") throw error;
    throw networkError();
  }
  if (!response.ok) throw await apiErrorFromResponse(response);
  return response;
}

export type DownloadedAttachment = { blob: Blob; fileName: string | null };

export async function fetchAttachmentFile(
  contractId: string,
  attachmentId: string,
  { preview = false, signal }: { preview?: boolean; signal?: AbortSignal } = {},
): Promise<DownloadedAttachment> {
  const path = attachmentPath(contractId, attachmentId);
  const response = await request(preview ? `${path}/preview` : path, { method: "GET", signal });
  return {
    blob: await response.blob(),
    fileName: fileNameFromDisposition(response.headers.get("Content-Disposition")),
  };
}

export async function sendContractAttachment(
  contractId: string,
  file: Blob,
  options: { onProgress?: (progress: UploadProgress) => void; signal?: AbortSignal } = {},
): Promise<ContractAttachment> {
  const body = await uploadWithProgress<components["schemas"]["ContractAttachmentBody"]>(`/contracts/${contractId}/attachments`, file, options);
  return body.data;
}

export async function removeContractAttachment(contractId: string, attachmentId: string): Promise<void> {
  await request(attachmentPath(contractId, attachmentId), { method: "DELETE" });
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
