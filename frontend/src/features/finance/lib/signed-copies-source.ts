import type { QueryClient } from "@tanstack/react-query";

import type { UploadOptions } from "@/lib/api/upload";
import type { UploadPurpose } from "@/lib/api/upload-paths";

import {
  fetchAttachmentFile,
  refreshAfterAttachmentChange,
  removeContractAttachment,
  sendContractAttachment,
  type DownloadedAttachment,
} from "../api/contract-attachments";
import { attachmentsOf, type ContractAttachment } from "../api/contract-attachments-contract";
import type { Contract } from "../api/contracts";
import type { QueueRules } from "./signed-copies-queue";

export type SendAttachmentOptions = Pick<UploadOptions, "onProgress" | "onUpload" | "signal" | "companyId">;

export type SignedCopiesSource = {
  id: string;
  number: string | null;
  closed?: boolean;
  attachments: ContractAttachment[];
  updatePermission: string;
  purpose: UploadPurpose;
  fetchFile: (attachmentId: string, options?: { preview?: boolean; signal?: AbortSignal }) => Promise<DownloadedAttachment>;
  send: (file: File, options: SendAttachmentOptions, key: number) => Promise<unknown>;
  remove: (attachmentId: string) => Promise<void>;
  refresh: (queryClient: QueryClient) => Promise<unknown>;
  rules?: QueueRules;
};

export function contractSignedCopies(contract: Contract): SignedCopiesSource {
  return {
    id: contract.id,
    number: contract.number,
    closed: contract.status === "closed",
    attachments: attachmentsOf(contract),
    updatePermission: "contract:update",
    purpose: "finance_contract_attachment",
    fetchFile: (attachmentId, options) => fetchAttachmentFile(contract.id, attachmentId, options),
    send: (file, options) => sendContractAttachment(contract.id, file, options),
    remove: (attachmentId) => removeContractAttachment(contract.id, attachmentId),
    refresh: (queryClient) => refreshAfterAttachmentChange(queryClient, contract.id),
  };
}
