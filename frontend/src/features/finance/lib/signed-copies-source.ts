import type { QueryClient } from "@tanstack/react-query";

import type { UploadProgress } from "@/lib/api/upload";

import {
  fetchAttachmentFile,
  refreshAfterAttachmentChange,
  removeContractAttachment,
  sendContractAttachment,
  type DownloadedAttachment,
} from "../api/contract-attachments";
import { attachmentsOf, type ContractAttachment } from "../api/contract-attachments-contract";
import type { Contract } from "../api/contracts";

export type SendAttachmentOptions = {
  onProgress?: (progress: UploadProgress) => void;
  signal?: AbortSignal;
  companyId?: string;
};

export type SignedCopiesSource = {
  id: string;
  number: string | null;
  attachments: ContractAttachment[];
  updatePermission: string;
  fetchFile: (attachmentId: string, options?: { preview?: boolean; signal?: AbortSignal }) => Promise<DownloadedAttachment>;
  send: (file: Blob, options: SendAttachmentOptions) => Promise<unknown>;
  remove: (attachmentId: string) => Promise<void>;
  refresh: (queryClient: QueryClient) => Promise<unknown>;
};

export function contractSignedCopies(contract: Contract): SignedCopiesSource {
  return {
    id: contract.id,
    number: contract.number,
    attachments: attachmentsOf(contract),
    updatePermission: "contract:update",
    fetchFile: (attachmentId, options) => fetchAttachmentFile(contract.id, attachmentId, options),
    send: (file, options) => sendContractAttachment(contract.id, file, options),
    remove: (attachmentId) => removeContractAttachment(contract.id, attachmentId),
    refresh: (queryClient) => refreshAfterAttachmentChange(queryClient, contract.id),
  };
}
