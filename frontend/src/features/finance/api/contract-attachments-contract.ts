import type { components } from "@/lib/api/schema";

import type { Contract } from "./contracts";

export type ContractAttachment = components["schemas"]["ContractAttachmentData"];
export type AttachmentPerson = components["schemas"]["AttachmentMemberData"];

export const CONTRACT_ATTACHMENT_LIMIT_CODE = "attachment_limit";

export function attachmentsOf(contract: Contract): ContractAttachment[] {
  return contract.attachments ?? [];
}

export function isSigned(contract: Contract): boolean {
  return contract.signed;
}

export function signedQuery(signed: boolean | null): { signed?: string } {
  return signed === null ? {} : { signed: String(signed) };
}
