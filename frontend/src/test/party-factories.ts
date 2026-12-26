import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { Company, CompanyPurge } from "@/lib/account/queries";
import type { CompanyPurgeRequest } from "@/lib/records/company-purge";

import { aCompany } from "./factories";

export const OWNER_MEMBERSHIP: ActiveCompany["membership"] = {
  member_id: "01960000-0000-7000-8000-0000000000a1",
  role: "owner",
  permissions: [],
};

export const SCHEDULED_AT = "2026-10-17T17:30:00Z";
export const SCHEDULED_AT_TEXT = "17/10/2026 às 14:30";

export function aScheduledPurge(overrides: Partial<CompanyPurge> = {}): CompanyPurge {
  return {
    status: "scheduled",
    purge_at: SCHEDULED_AT,
    requested_by: "01960000-0000-7000-8000-000000000001",
    requested_by_name: "Lauro Tavares",
    ...overrides,
  };
}

export function aPurgeRequest(overrides: Partial<CompanyPurgeRequest> = {}): CompanyPurgeRequest {
  return {
    id: "p1",
    company_id: "c1",
    requested_by: "01960000-0000-7000-8000-000000000001",
    channel: "whatsapp",
    status: "awaiting_code",
    purge_at: null,
    canceled_by: null,
    created_at: "2026-10-16T17:30:00Z",
    ...overrides,
  };
}

export function aCanceledRequest(overrides: Partial<CompanyPurgeRequest> = {}): CompanyPurgeRequest {
  return aPurgeRequest({
    status: "canceled",
    purge_at: SCHEDULED_AT,
    canceled_by: "01960000-0000-7000-8000-000000000001",
    ...overrides,
  });
}

export function aRemovedCompany(overrides: Partial<Company> = {}): Company {
  return aCompany({
    id: "c9",
    name: "Fazenda Antiga",
    kind: "farm",
    document: "52998224725",
    deleted_at: "2026-10-10T12:00:00Z",
    ...overrides,
  });
}
