import type { TemplateImage } from "../api/images";
import type {
  DocumentCatalog,
  DocumentDefinition,
  DocumentLimits,
  FreeField,
  IssuedForm,
  IssuedFormRow,
  Template,
  TemplateLimits,
  TemplateSummary,
} from "../api/types";

export const TEMPLATE_ID = "0193a000-0000-7000-8000-000000000010";
export const ISSUED_ID = "0193a000-0000-7000-8000-000000000501";
export const CONTRACT_ID = "0193a000-0000-7000-8000-000000000301";
export const PARTNER_ID = "0193a000-0000-7000-8000-000000000401";

export const DOCUMENT_LIMITS: DocumentLimits = {
  chars: 50000,
  chips: 300,
  body_blocks: 1000,
  pages: 10,
  free_fields: 30,
  free_field_label: 40,
  short_text_max_chars: { min: 1, max: 200, default: 60 },
  long_text_max_chars: { min: 1, max: 1000, default: 1000 },
  long_text_line_feeds: 50,
  number: { max_decimals: 3, default_decimals: 2, min: "0", max: "100000000000" },
  money_max_cents: 10000000000000,
  signature_lines: { min: 1, max: 4 },
  signature_label: 40,
  signature_caption: 60,
};

export const LIMITS: TemplateLimits = { lengths: { name: 60 }, document: DOCUMENT_LIMITS, designed: { images: 10, image_width_mm: { min: 10, max: 160 }, table_columns: 6, table_rows: 60, table_cells: 200, document_cells: 400 } };

const ALL = ["none", "partner", "purchase_contract", "sale_contract"] as const;
const RECORD = ["partner", "purchase_contract", "sale_contract"] as const;
const CONTRACTS = ["purchase_contract", "sale_contract"] as const;

export const CATALOG: DocumentCatalog = {
  groups: [
    {
      key: "company",
      label: "Empresa",
      variables: [
        { key: "company.name", label: "Nome", sources: [...ALL] },
        { key: "company.document", label: "CPF/CNPJ", sample: "12.345.678/0001-90", sources: [...ALL] },
        { key: "company.legal_name", label: "Razão social", sources: [...ALL] },
      ],
    },
    {
      key: "partner",
      label: null,
      variables: [
        { key: "partner.name", label: "Nome", sources: [...RECORD] },
        { key: "partner.document", label: "CPF/CNPJ", sample: "529.982.247-25", sources: [...RECORD] },
        { key: "partner.state_registration", label: "Inscrição estadual", sample: "123456789", sources: [...RECORD] },
      ],
    },
    {
      key: "contract",
      label: "Contrato",
      variables: [
        { key: "contract.number", label: "Número", sample: "004/2026", sources: [...CONTRACTS] },
        { key: "contract.premium_per_sack", label: "Adicional por saca", sample: "R$ 2,00 por saca", sources: ["purchase_contract"] },
      ],
    },
    {
      key: "date",
      label: "Data",
      variables: [
        { key: "date.today", label: "Hoje", sample: "21/12/2026", sources: [...ALL] },
        { key: "date.today_words", label: "Hoje por extenso", sample: "21 de dezembro de 2026", sources: [...ALL] },
      ],
    },
    { key: "document", label: "Documento", variables: [{ key: "document.number", label: "Número do documento", sample: "Nº 0001", sources: [...ALL] }] },
  ],
  partner_roles: [
    { key: "seller", label: "Vendedor" },
    { key: "buyer", label: "Comprador" },
    { key: "producer", label: "Produtor" },
    { key: "partner", label: "Parceiro" },
  ],
  free_field_types: [
    { key: "short_text", label: "Texto curto" },
    { key: "long_text", label: "Texto longo" },
    { key: "number", label: "Número" },
    { key: "money", label: "Valor em R$" },
    { key: "date", label: "Data" },
  ],
};

export function aFreeField(overrides: Partial<FreeField> = {}): FreeField {
  return { id: "f_localent", label: "Local de entrega", type: "short_text", max_chars: 60, required: false, ...overrides } as FreeField;
}

export function aDefinition(overrides: Partial<DocumentDefinition> = {}): DocumentDefinition {
  return {
    format: 1,
    kind: "document",
    data_source: "purchase_contract",
    partner_role: "seller",
    free_fields: [aFreeField()],
    body: [
      {
        type: "heading",
        level: 1,
        align: "center",
        content: [
          { type: "text", text: "CONTRATO Nº " },
          { type: "variable", key: "contract.number" },
        ],
      },
      {
        type: "paragraph",
        align: "justify",
        content: [
          { type: "text", text: "VENDEDOR: ", marks: ["bold"] },
          { type: "variable", key: "partner.name", marks: ["bold"] },
          { type: "line_break" },
          { type: "text", text: "Entrega em " },
          { type: "free_field", id: "f_localent" },
        ],
      },
    ],
    signatures: null,
    ...overrides,
  };
}

export function aSummary(overrides: Partial<TemplateSummary> = {}): TemplateSummary {
  return {
    id: TEMPLATE_ID,
    name: "Contrato de compra de grãos",
    kind: "document",
    data_source: "purchase_contract",
    status: "published",
    published_version: 1,
    has_draft: false,
    archived: false,
    issued_count: 3,
    required_permissions: ["contract:read"],
    ...overrides,
  };
}

export function aTemplate(overrides: Partial<Template> = {}): Template {
  const definition = aDefinition();
  return {
    ...aSummary({ status: "draft", published_version: null, has_draft: true }),
    published: null,
    draft: { number: 1, definition, row_version: 1, updated_at: "2026-12-21T14:32:00-03:00" },
    ...overrides,
  };
}

export function aPublishedTemplate(overrides: Partial<Template> = {}): Template {
  return {
    ...aSummary(),
    published: { number: 1, definition: aDefinition(), layout_revision: 1 },
    draft: null,
    ...overrides,
  };
}

export function anImage(overrides: Partial<TemplateImage> = {}): TemplateImage {
  return {
    id: "0193a000-0000-7000-8000-000000000601",
    name: "Fachada",
    purpose: "image",
    media_type: "image/jpeg",
    width_px: 1600,
    height_px: 900,
    size_bytes: 312_000,
    uploaded_at: "2026-12-20T15:00:00Z",
    ...overrides,
  };
}

export const SVG_PAGE = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 210 297"><rect width="210" height="297" fill="white"/></svg>';

export function anIssuedRow(overrides: Partial<IssuedFormRow> = {}): IssuedFormRow {
  return {
    id: ISSUED_ID,
    template_id: TEMPLATE_ID,
    template_name: "Contrato de compra de grãos",
    template_version: 2,
    number: 1,
    number_text: "Nº 0001",
    issued_at: "2026-12-21T14:30:00-03:00",
    issued_by_name: "Maria Souza",
    duplicated_from_id: null,
    duplicated_from_number_text: null,
    kind: "document",
    data_source: "purchase_contract",
    record_id: CONTRACT_ID,
    record_label: "Contrato 004/2026 · João da Silva",
    ...overrides,
  };
}

export function anIssuedForm(overrides: Partial<IssuedForm> = {}): IssuedForm {
  return {
    ...anIssuedRow(),
    values: null,
    file_size: 86016,
    page_count: 3,
    document_values: {
      record: { source: "purchase_contract", id: CONTRACT_ID, label: "Contrato 004/2026 · João da Silva" },
      today: "2026-12-21",
      variables: {
        "contract.number": { group: "Contrato", label: "Número", text: "004/2026" },
        "partner.name": { group: "Vendedor", label: "Nome", text: "João da Silva" },
        "partner.state_registration": { group: "Vendedor", label: "Inscrição estadual", text: null },
      },
      free_fields: {
        f_localent: { label: "Local de entrega", type: "short_text", value: "Armazém 3, Rio Verde", text: "Armazém 3, Rio Verde" },
        f_obsxxxxx: { label: "Observações", type: "long_text", value: null, text: null },
      },
    },
    ...overrides,
  };
}
