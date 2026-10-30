import type { components } from "@/lib/api/schema";

import type { Contract } from "./contracts";

type Person = components["schemas"]["PersonData"];

export type ContractAttachmentKind = "photo" | "document";

export type ContractAttachment = {
  id: string;
  kind: ContractAttachmentKind;
  content_type: string;
  size_bytes: number;
  file_name: string;
  uploaded_by: Person;
  uploaded_at: string;
  removed_by: Person | null;
  removed_at: string | null;
};

export type ContractAttachmentBody = { data: ContractAttachment };

export const CONTRACT_ATTACHMENT_LIMIT_CODE = "attachment_limit";

export function attachmentsOf(contract: Contract): ContractAttachment[] {
  const value: unknown = Reflect.get(contract, "attachments");
  return Array.isArray(value) ? (value as ContractAttachment[]) : [];
}

export function isSigned(contract: Contract): boolean {
  const value: unknown = Reflect.get(contract, "signed");
  return typeof value === "boolean" ? value : attachmentsOf(contract).some((each) => each.removed_at === null);
}

export const SIGNED_FILTER_PARAM = "signed";

export function signedQuery(signed: boolean | null): { signed?: boolean } {
  return signed === null ? {} : { signed };
}
