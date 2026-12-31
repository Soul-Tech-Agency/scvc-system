import type { QueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { uploadWithProgress, type UploadOptions } from "@/lib/api/upload";
import { fileNameFromDisposition } from "@/lib/files";

import type { SignedCopiesSource } from "../../lib/signed-copies-source";
import { serviceContractKeys } from "./keys";
import type { ServiceContract, ServiceContractAttachment } from "./types";

export async function fetchServiceAttachmentFile(
  contractId: string,
  attachmentId: string,
  { preview = false, signal }: { preview?: boolean; signal?: AbortSignal } = {},
) {
  const options = {
    params: { path: { id: contractId, attachment_id: attachmentId } },
    parseAs: "blob" as const,
    signal,
  };
  const result = preview
    ? await api.GET("/service-contracts/{id}/attachments/{attachment_id}/preview", options)
    : await api.GET("/service-contracts/{id}/attachments/{attachment_id}", options);
  return {
    blob: dataOf(result as { data?: Blob }),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")),
  };
}

export async function sendServiceAttachment(
  contractId: string,
  file: File,
  options: Pick<UploadOptions, "onProgress" | "onUpload" | "signal" | "companyId"> = {},
): Promise<ServiceContractAttachment> {
  const body = await uploadWithProgress<components["schemas"]["ContractAttachmentBody"]>(
    `/service-contracts/${contractId}/attachments`,
    file,
    {
      ...options,
      fileName: file.name,
      staged: { purpose: "finance_service_contract_attachment", target: { service_contract_id: contractId } },
    },
  );
  return body.data;
}

export async function removeServiceAttachment(contractId: string, attachmentId: string): Promise<void> {
  await api.DELETE("/service-contracts/{id}/attachments/{attachment_id}", {
    params: { path: { id: contractId, attachment_id: attachmentId } },
  });
}

export function refreshAfterServiceAttachment(queryClient: QueryClient, contractId: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: serviceContractKeys.detail(contractId) }),
    queryClient.invalidateQueries({ queryKey: serviceContractKeys.lists() }),
  ]);
}

export function serviceSignedCopies(contract: ServiceContract): SignedCopiesSource {
  return {
    id: contract.id,
    number: contract.number,
    closed: contract.status === "closed",
    attachments: contract.attachments ?? [],
    updatePermission: "service_contract:update",
    purpose: "finance_service_contract_attachment",
    fetchFile: (attachmentId, options) => fetchServiceAttachmentFile(contract.id, attachmentId, options),
    send: (file, options) => sendServiceAttachment(contract.id, file, options),
    remove: (attachmentId) => removeServiceAttachment(contract.id, attachmentId),
    refresh: (queryClient) => refreshAfterServiceAttachment(queryClient, contract.id),
  };
}
