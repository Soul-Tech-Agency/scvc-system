export type DocumentType =
  | "nota_fiscal"
  | "boleto"
  | "cupom"
  | "contrato"
  | "pedido"
  | "comprovante"
  | "recibo"
  | "outro";

export type TargetKind = "title" | "settlement";

export type DocumentTarget = { target: TargetKind | "card_bill_payment"; id: string };

export type SignatureVerdict = "valid" | "valid_unchained" | "invalid" | "absent";

export type FieldsSource = "manual" | "xml" | "digitable_line";

export type PersonRef = { user_id: string; name: string };

export type DocumentVersionInfo = {
  id: string;
  number: number;
  media: string;
  content_type: string;
  size_bytes: number;
  sha256: string;
  uploaded_by: PersonRef | null;
  uploaded_at: string;
};

export type DocumentLink = {
  id: string;
  target: TargetKind;
  title_id: string | null;
  settlement_id: string | null;
  settlement_reversed: boolean;
  proves_refund?: boolean;
  linked_by?: PersonRef | null;
  linked_at?: string;
  label?: string | null;
  title_kind?: "payable" | "receivable" | null;
};

export type DuplicateReason = "same_file" | "same_access_key" | "same_transaction";

export type DuplicateTargetRef = {
  target: TargetKind;
  title_id: string | null;
  settlement_id: string | null;
  label?: string | null;
  title_kind?: "payable" | "receivable" | null;
};

export type DuplicateHit = {
  document_id: string;
  file_name: string;
  reason: DuplicateReason;
  targets: DuplicateTargetRef[];
};

export type DocumentWarnings = {
  divergence: {
    amount: number;
    linked_net_total: number;
    settlements: { id: string; net: number }[];
  } | null;
  duplicates: { document_id: string; reason: "same_file" | "same_transaction" }[];
};

export type DocumentFieldValues = Record<string, string | number | null>;

export type CardBillPaymentLink = { id: string; card_bill_payment_id: string; reversed: boolean };

export type FinanceDocument = {
  id: string;
  type: DocumentType;
  refund?: boolean;
  file_name: string;
  original_name: string | null;
  captured_at: string | null;
  version: number;
  description: string | null;
  current_version: DocumentVersionInfo;
  previous_versions_count?: number;
  fields: DocumentFieldValues | null;
  fields_source: FieldsSource | null;
  locked_fields: string[];
  links: DocumentLink[];
  card_bill_payments?: CardBillPaymentLink[];
  links_count: number;
  warnings: DocumentWarnings;
  fiscal_invoice_id: string | null;
  signature?: SignatureVerdict | null;
  linked_existing?: boolean;
};

export type OffsetInfo = {
  id: string;
  contract_id: string;
  contract_number: string | null;
  sale_id: string;
  fiscal_notes: { invoice_id: string; access_key: string | null }[];
};

export type SettlementDocuments = {
  settlement_id: string;
  reversed: boolean;
  kind: "payment" | "offset" | "intercompany";
  net: number;
  settled_on?: string | null;
  installment_number?: number | null;
  offset: OffsetInfo | null;
  documents: FinanceDocument[];
};

export type TitleDocuments = {
  own: FinanceDocument[];
  settlements: SettlementDocuments[];
  by_type: Partial<Record<DocumentType, number>>;
};

export type TitleIndicators = {
  missing_receipt: boolean;
  missing_invoice: boolean;
  receipt_mismatch: boolean;
};

export type TitleDocumentInfo = {
  indicators: TitleIndicators;
  documents_count: number | null;
  documents_restricted: boolean;
  payroll: boolean;
};

export type SettlementDocumentInfo = {
  documents_count: number | null;
  receipt_missing: boolean;
};

export type XmlPreview = {
  fields: DocumentFieldValues;
  signature: SignatureVerdict;
  fiscal_note: { invoice_id: string } | null;
  existing_document: { id: string; file_name: string } | null;
  duplicates: DuplicateHit[];
};

export type DuplicateCheck = { duplicates: DuplicateHit[]; restricted_count: number };

export type UnlinkResult = { last_link: boolean; outcome: "kept" | "retained" | "purged" };

export type DocumentListParams = {
  receipt?: "with" | "without";
  invoice?: "with" | "without";
  mismatch?: boolean;
};

export type CreateDocumentInput = {
  type: DocumentType;
  fields: Record<string, string | number>;
  links: DocumentTarget[];
  file: File;
  capturedAt?: string | null;
  confirmDuplicate?: boolean;
  confirmUnverifiedSignature?: boolean;
  linkExisting?: boolean;
  upgradeExisting?: boolean;
  refund?: boolean;
  idempotencyKey: string;
};

export type PreviousVersion = {
  number: number;
  file_name: string;
  original_name: string | null;
  size_bytes: number;
  superseded_at: string;
  superseded_by: { name: string } | null;
};
