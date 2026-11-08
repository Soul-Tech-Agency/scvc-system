import type { ImportBatch, ImportCounts, ImportRowData } from "./api-types";

export const BATCH_ID = "01960000-0000-7000-8000-00000000b001";
export const KEY = "35261011222333000181550010000000121000000120";

export function aRow(overrides: Partial<ImportRowData> = {}): ImportRowData {
  return {
    id: "01960000-0000-7000-8000-00000000f001",
    parent_file_id: null,
    media: "xml",
    original_name: "nf-4821.xml",
    size_bytes: 3100,
    status: "analysed",
    result_code: "new",
    message: null,
    note: {
      access_key: KEY,
      number: "4821",
      series: "1",
      issued_on: "2026-10-14",
      total: 2196000,
      issuer: { name: "Agro Insumos Ltda", document: "11222333000181" },
      recipient: null,
      company_role: "recipient",
    },
    signature: "valid",
    signature_problem: null,
    protocol: null,
    has_duplicatas: false,
    source: "xml",
    partner: null,
    partner_draft: null,
    existing: null,
    attached_to: [],
    link_suggestion: null,
    invoice_id: null,
    paired_with: null,
    fields: null,
    ...overrides,
  };
}

export function aCounts(overrides: Partial<ImportCounts> = {}): ImportCounts {
  return {
    total: 1,
    expanding: 0,
    new: 1,
    new_attached: 0,
    pdf_ready: 0,
    pdf_with_xml: 0,
    duplicate_in_batch: 0,
    already_imported: 0,
    removed: 0,
    upgrade_available: 0,
    pdf_pending: 0,
    signature_not_verified: 0,
    refused: 0,
    needs_decision: 0,
    ...overrides,
  };
}

export function aBatch(overrides: Partial<ImportBatch> = {}): ImportBatch {
  const files = overrides.files ?? [aRow()];
  return {
    id: BATCH_ID,
    status: "open",
    source: "screen",
    created_at: "2026-11-07T09:14:00Z",
    expires_at: new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString(),
    confirmed_at: null,
    progress: { total: files.length, analysed: files.length },
    counts: aCounts({ total: files.length }),
    analysis_sha256: "a".repeat(64),
    files,
    ...overrides,
  };
}
