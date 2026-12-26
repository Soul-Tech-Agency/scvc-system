export type TemplateKind = "document" | "form";
export type DataSource = "none" | "partner" | "purchase_contract" | "sale_contract";
export type IssuedDataSource = DataSource | "purchase";
export type PartnerRole = "seller" | "buyer" | "producer" | "partner";
export type FreeFieldType = "short_text" | "long_text" | "number" | "money" | "date";
export type Align = "left" | "center" | "right" | "justify";
export type Mark = "bold" | "italic" | "underline";
export type CatalogGroupKey = "company" | "partner" | "contract" | "date" | "document";

export type PathMessage = { path: string; message: string; offset?: number };

export type TextInline = { type: "text"; text: string; marks?: Mark[] };
export type VariableInline = { type: "variable"; key: string; marks?: Mark[] };
export type FreeFieldInline = { type: "free_field"; id: string; marks?: Mark[] };
export type LineBreakInline = { type: "line_break" };
export type Inline = TextInline | VariableInline | FreeFieldInline | LineBreakInline;

export type PlainInline =
  | { type: "text"; text: string }
  | { type: "variable"; key: string }
  | { type: "free_field"; id: string };

export type HeadingBlock = { type: "heading"; level: 1 | 2; align: Align; content: Inline[] };
export type ParagraphBlock = { type: "paragraph"; align: Align; content: Inline[] };
export type ListBlock = {
  type: "list";
  style: "numbered" | "bulleted";
  align: Align;
  items: { content: Inline[] }[];
};
export type PageBreakBlock = { type: "page_break" };
export type TableLook = "lines" | "grid" | "bands";
export type TableColumn = { width: number; align: Align };
export type TableBlock = {
  type: "table";
  look: TableLook;
  header_row: boolean;
  columns: TableColumn[];
  rows: { content: Inline[] }[][];
};
export type ImageAlign = Exclude<Align, "justify">;
export type ImageBlock = { type: "image"; image_id: string; width_mm: number; align: ImageAlign };
export type BodyBlock = HeadingBlock | ParagraphBlock | ListBlock | PageBreakBlock | TableBlock | ImageBlock;

export type FreeField = {
  id: string;
  label: string;
  type: FreeFieldType;
  max_chars?: number;
  decimals?: number;
  required: boolean;
};

export type SignatureLine = { label: PlainInline[]; caption: PlainInline[] };

export type StylePreset = "classico" | "moderno" | "campo" | "formal";
export type DocumentFont = "dejavu_sans" | "liberation_sans" | "liberation_serif";
export type SectionLook = "plain" | "ruled" | "boxed";
export type Spacing = "compact" | "normal" | "wide";
export type FooterCompanyItem = "name" | "document" | "state_registration" | "address";

export type DocumentStyle = { preset: StylePreset; accent: string; font: DocumentFont; section: SectionLook; spacing: Spacing };
export type HeaderLogo = { source: "company" } | { source: "template"; logo_id: string | null } | { source: "none" };
export type DocumentHeader = { logo: HeaderLogo; title: string; subtitle: string | null };
export type DocumentFooter = { company: FooterCompanyItem[]; text: string | null };

export type DocumentDefinition = {
  format: 1 | 2;
  style?: DocumentStyle;
  header?: DocumentHeader;
  footer?: DocumentFooter;
  kind: "document";
  data_source: DataSource;
  partner_role: PartnerRole | null;
  free_fields: FreeField[];
  body: BodyBlock[];
  signatures: { lines: SignatureLine[] } | null;
};

export type FormDefinition = { format: number; kind: "form" } & Record<string, unknown>;
export type Definition = DocumentDefinition | FormDefinition;

export type TemplateSummary = {
  id: string;
  name: string;
  kind: TemplateKind;
  data_source?: DataSource | null;
  status: "draft" | "published";
  published_version: number | null;
  has_draft: boolean;
  archived: boolean;
  issued_count?: number | null;
  required_permissions?: ("partner:read" | "contract:read")[];
};

export type VersionBody = { number: number; definition: Definition; layout_revision: number };
export type DraftBody = { number: number; definition: Definition; row_version: number; updated_at: string; edited_by_assistant?: boolean };

export type Template = TemplateSummary & {
  published?: VersionBody | null;
  draft?: DraftBody | null;
  copied_from_id?: string | null;
};

export type Page<T> = { items: T[]; total: number; page: number; per_page: number };

export type TemplateListQuery = {
  status?: "draft" | "published" | "archived";
  kind?: TemplateKind;
  data_source?: DataSource;
  usable?: boolean;
  search?: string;
  page?: number;
};

export type DocumentLimits = {
  chars: number;
  chips: number;
  body_blocks: number;
  pages: number;
  free_fields: number;
  free_field_label: number;
  short_text_max_chars: { min: number; max: number; default: number };
  long_text_max_chars: { min: number; max: number; default: number };
  long_text_line_feeds?: number;
  number: { max_decimals: number; default_decimals: number; min: string; max: string };
  money_max_cents: number;
  signature_lines: { min: number; max: number };
  signature_label: number;
  signature_caption: number;
};

export type TableLimits = { table_columns: number; table_rows: number; table_cells: number; document_cells: number };

export type DesignedLimits = TableLimits & { images?: number; image_width_mm?: { min: number; max: number } };

export type TemplateLimits = { lengths?: { name?: number }; document: DocumentLimits; designed?: DesignedLimits; designed_format?: boolean } & Record<string, unknown>;

export type CatalogVariable = { key: string; label: string; sample?: string; sources: DataSource[] };
export type CatalogGroup = { key: CatalogGroupKey; label: string | null; variables: CatalogVariable[] };
export type DocumentCatalog = {
  groups: CatalogGroup[];
  partner_roles: { key: PartnerRole; label: string }[];
  free_field_types: { key: FreeFieldType; label: string }[];
};

export type DocumentBuilderPreview = {
  pages: string[];
  page_count: number | null;
  too_long: boolean;
  details: PathMessage[];
  page_starts?: (string | null)[];
  warnings?: PathMessage[];
};

export type DocumentIssuePreview = {
  template_version: number;
  pages: string[];
  page_count: number | null;
  too_long: boolean;
  record_label?: string | null;
  missing: string[];
  invalid: PathMessage[];
};

export type FreeValue = string | number | null;
export type FreeValues = Record<string, FreeValue>;

export type IssuePreviewBody = { template_version: number; record_id?: string | null; free_values: FreeValues };

export type IssueBody = {
  request_id: string;
  template_id: string;
  template_version: number;
  record_id?: string | null;
  free_values: FreeValues;
};

export type ContractPick = {
  id: string;
  number: string | null;
  partner_name: string | null;
  product_name: string | null;
  harvest_name: string | null;
  quantity_grams: number;
  quantity_text: string;
  status: "open" | "closed";
  created_at: string;
};

export type IssuedFormRow = {
  id: string;
  template_id: string;
  template_name: string;
  template_version: number;
  number: number;
  number_text: string;
  issued_at: string;
  issued_by_name: string | null;
  issued_by?: string;
  page_count?: number;
  duplicated_from_id?: string | null;
  duplicated_from_number_text?: string | null;
  kind: TemplateKind;
  data_source?: IssuedDataSource | null;
  record_id?: string | null;
  record_label?: string | null;
};

export type DocumentValues = {
  record: { source: Exclude<IssuedDataSource, "none">; id: string; label: string } | null;
  today: string;
  variables: Record<string, { group: string; label: string; text: string | null }>;
  free_fields: Record<string, { label: string; type: FreeFieldType; value: FreeValue; text: string | null }>;
};

export type IssuedForm = IssuedFormRow & {
  values?: Record<string, unknown> | null;
  document_values?: DocumentValues | null;
  file_size: number;
  page_count?: number;
};

export type IssuedListQuery = {
  template_id?: string;
  kind?: TemplateKind;
  number?: number;
  from?: string;
  to?: string;
  search?: string;
  page?: number;
};
