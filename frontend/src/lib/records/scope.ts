import { COMPANY_HEADER } from "@/lib/api/client";

export type RecordScope = {
  companyId?: string;
};

export type RequestScope = RecordScope & {
  signal?: AbortSignal;
};

export function scopeKey({ companyId }: RecordScope = {}): RecordScope {
  return companyId ? { companyId } : {};
}

export function companyHeader({ companyId }: RecordScope = {}) {
  return companyId ? { [COMPANY_HEADER]: companyId } : undefined;
}
