import type { CompanyExport, CompanyExportsPage } from "../api/company-exports";

export const EXPORTS_NOW = new Date("2026-10-16T15:00:00Z");

export function aReadyExport(overrides: Partial<CompanyExport> = {}): CompanyExport {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    company_name: "Cerealista Antiga",
    status: "ready",
    size_bytes: 50_646_221,
    ready_at: "2026-10-15T18:02:00Z",
    expires_at: "2026-11-14T18:02:00Z",
    refusal: null,
    ...overrides,
  };
}

export function aBuildingExport(overrides: Partial<CompanyExport> = {}): CompanyExport {
  return {
    id: "01960000-0000-7000-8000-0000000000e2",
    company_name: "Fazenda Santa Luzia",
    status: "building",
    size_bytes: null,
    ready_at: null,
    expires_at: null,
    refusal: null,
    ...overrides,
  };
}

export function anExpiredExport(overrides: Partial<CompanyExport> = {}): CompanyExport {
  return {
    id: "01960000-0000-7000-8000-0000000000e3",
    company_name: "Fazenda Velha",
    status: "expired",
    size_bytes: null,
    ready_at: "2026-08-10T18:00:00Z",
    expires_at: "2026-09-09T18:00:00Z",
    refusal: null,
    ...overrides,
  };
}

export function exportsPage(
  data: CompanyExport[],
  { page = 1, total = data.length }: { page?: number; total?: number } = {},
): CompanyExportsPage {
  return { data, meta: { page, per_page: 100, total } };
}
