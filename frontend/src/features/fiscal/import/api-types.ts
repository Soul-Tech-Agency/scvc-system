export type ImportBatchStatus = "open" | "confirming" | "confirmed" | "expired" | "discarded";

export type ImportBatchSource = "screen" | "assistant";

export type ImportFileStatus =
  | "expanding"
  | "expanded"
  | "analysed"
  | "refused"
  | "discarded"
  | "imported"
  | "restored"
  | "upgraded"
  | "already_imported"
  | "skipped";

export type ImportMedia = "xml" | "pdf" | "zip";

export type ImportSignature =
  | "valid"
  | "valid_legacy_chain"
  | "valid_unchained"
  | "invalid"
  | "absent";

export type ImportPartyRef = { name: string | null; document: string | null };

export type ImportNote = {
  access_key: string | null;
  number: string | null;
  series: string | null;
  issued_on: string | null;
  total: number | null;
  issuer: ImportPartyRef | null;
  recipient: ImportPartyRef | null;
  company_role: "recipient" | "issuer" | null;
};

export type ImportPartnerDraft = {
  name: string | null;
  document: string | null;
  types: string[];
  state_registration: string | null;
  address: Record<string, string | null> | null;
  phone: string | null;
};

export type ImportLinkSuggestion = {
  kind: "purchase" | "input_purchase" | "freight" | "sale" | "title";
  id: string;
  label: string;
  date: string;
  total?: number | null;
};

export type ImportPdfFields = {
  access_key?: string;
  number?: string;
  series?: string;
  issuer_document?: string;
  issuer_name?: string;
  recipient_document?: string;
  issued_on?: string;
  total?: number;
};

export type ImportExisting = {
  invoice_id: string;
  removed: boolean;
  issued_by_system?: boolean;
};

export type ImportAttachedTo = { title_id: string; description: string | null };

export type ImportRowData = {
  id: string;
  parent_file_id: string | null;
  media: ImportMedia;
  original_name: string;
  size_bytes: number;
  status: ImportFileStatus;
  result_code: string | null;
  message: string | null;
  note: ImportNote | null;
  signature: ImportSignature | null;
  signature_problem: string | null;
  protocol: { status: string; number: string | null } | null;
  has_duplicatas: boolean;
  source: "xml" | "pdf_typed" | null;
  partner: { id: string; name: string; removed: boolean } | null;
  partner_draft: ImportPartnerDraft | null;
  existing: ImportExisting | null;
  attached_to: ImportAttachedTo[];
  link_suggestion: ImportLinkSuggestion | null;
  invoice_id: string | null;
  paired_with: string | null;
  duplicate_of?: string | null;
  fields: ImportPdfFields | null;
};

export type ImportCounts = {
  total: number;
  expanding: number;
  new: number;
  new_attached: number;
  pdf_ready: number;
  pdf_with_xml: number;
  duplicate_in_batch: number;
  already_imported: number;
  removed: number;
  upgrade_available: number;
  pdf_pending: number;
  signature_not_verified: number;
  refused: number;
  needs_decision: number;
  imported?: number;
  restored?: number;
  upgraded?: number;
  skipped?: number;
};

export type ImportBatch = {
  id: string;
  status: ImportBatchStatus;
  source: ImportBatchSource;
  created_at: string;
  expires_at: string;
  confirmed_at: string | null;
  progress: { total: number; analysed: number };
  counts: ImportCounts;
  analysis_sha256: string;
  files: ImportRowData[];
};

export type ImportBatchSummary = Omit<ImportBatch, "files"> & { files?: ImportRowData[] };

export type ImportConfirmItem = {
  file_id: string;
  action: "import" | "skip";
  keep_unverified_signature?: boolean;
  restore?: boolean;
  upgrade?: boolean;
};

export type ImportConfirmResult = { data: { summary: ImportRowData[] } };

export type ImportPage<T> = { data: T; meta?: { page: number; per_page: number; total: number } };
