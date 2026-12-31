import type { components } from "@/lib/api/schema";

type UserData = components["schemas"]["UserData"];
type CompanyData = components["schemas"]["CompanyData"];
type SessionData = components["schemas"]["SessionData"];
type PartnerData = components["schemas"]["PartnerData"];
type PartnerListItemData = components["schemas"]["PartnerListItemData"];
type PartnerDetailData = components["schemas"]["PartnerDetailData"];
type FreightData = components["schemas"]["FreightData"];
type ProductData = components["schemas"]["ProductData"];
type HarvestData = components["schemas"]["HarvestData"];
type MovementData = components["schemas"]["MovementData"];
type MovementLineData = components["schemas"]["MovementLineData"];
type StockBalanceData = components["schemas"]["StockBalanceData"];
type ScaleReviewSummaryData = components["schemas"]["ScaleReviewSummaryData"];
type ScaleReviewTicketIdsData = components["schemas"]["ScaleReviewTicketIdsData"];
type MemberDetailsData = components["schemas"]["MemberDetailsData"];
type IntegrationKeyData = components["schemas"]["IntegrationKeyData"];
type InvoiceDetailData = components["schemas"]["InvoiceDetailData"];
type IssueData = components["schemas"]["IssueData"];

export function aUser(overrides: Partial<UserData> = {}): UserData {
  return {
    id: "01960000-0000-7000-8000-000000000001",
    name: "Lauro Nunes Tavares",
    email: "lauro@fazenda.com.br",
    email_proven: true,
    phone: "+5514999991111",
    phone_proven: true,
    document: "52998224725",
    confirmed_at: "2026-10-10T11:00:00Z",
    created_at: "2026-10-10T10:58:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aCompany(overrides: Partial<CompanyData> = {}): CompanyData {
  return {
    id: "01960000-0000-7000-8000-0000000000c1",
    name: "Cerealista Boa Safra",
    document: "11222333000181",
    kind: "grain_merchant",
    membership: {
      member_id: "01960000-0000-7000-8000-0000000000a1",
      role: "owner",
      permissions: [],
      effective_permissions: [],
    },
    created_at: "2026-10-10T11:00:00Z",
    deleted_at: null,
    purge: null,
    assistant_enabled: false,
    ...overrides,
  };
}

export function aSession(overrides: Partial<SessionData> = {}): SessionData {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    current: true,
    ip: "177.12.0.1",
    user_agent:
      "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0 Safari/537.36",
    created_at: "2026-10-10T11:12:00Z",
    expires_at: "2026-11-09T11:12:00Z",
    ended_at: null,
    ...overrides,
  };
}

const CPF_DIGITS = 11;

export function aPartner(overrides: Partial<PartnerData> = {}): PartnerData {
  const phone = "phone" in overrides ? (overrides.phone ?? null) : "+5514999992222";
  const document = "document" in overrides ? (overrides.document ?? null) : "52998224725";
  const missing_fields: PartnerData["missing_fields"] = [
    ...(document ? [] : (["document"] as const)),
    ...(phone ? [] : (["phone"] as const)),
  ];
  const person_kind: PartnerData["person_kind"] =
    document && document.length > CPF_DIGITS ? "company" : "individual";
  return {
    id: "01960000-0000-7000-8000-0000000000b1",
    name: "João da Silva",
    document,
    person_kind,
    incomplete: missing_fields.length > 0,
    missing_fields,
    phone,
    phones: phone ? [{ phone, label: null, is_main: true }] : [],
    types: ["producer"],
    state_registration: null,
    address: null,
    created_at: "2026-10-10T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aPartnerListItem(overrides: Partial<PartnerListItemData> = {}): PartnerListItemData {
  const { documents_count = 0, matched_document = null, ...partner } = overrides;
  return { ...aPartner(partner), documents_count, matched_document };
}

export function aPartnerDetail(overrides: Partial<PartnerDetailData> = {}): PartnerDetailData {
  const { documents = [], ...partner } = overrides;
  return { ...aPartner(partner), documents };
}

export function anIncompletePartner(overrides: Partial<PartnerData> = {}): PartnerData {
  return aPartner({
    id: "01960000-0000-7000-8000-0000000000b9",
    name: "Maria Sem Documento",
    document: null,
    phone: null,
    ...overrides,
  });
}

export function aTicketFreight(overrides: Partial<FreightData> = {}): FreightData {
  return {
    id: "01960000-0000-7000-8000-0000000000f1",
    ticket_id: "01960000-0000-7000-8000-0000000000e1",
    ticket_scale_code: "48213",
    carrier_id: "01960000-0000-7000-8000-0000000000b7",
    carrier_name: "Transp. Alfa",
    terms: "cif",
    company_pays: true,
    payment: { method: "per_ton", rate: 30_000, measure: "18", value: 540_000, due_on: "2026-11-20" },
    informed_value: null,
    created_at: "2026-10-14T13:00:00Z",
    deleted_at: null,
    title_id: null,
    title_description: null,
    title_amount: null,
    title_status: null,
    title_overdue: null,
    title_next_due_on: null,
    title_installments_count: null,
    title_has_settlements: null,
    ...overrides,
  };
}

export function aProduct(overrides: Partial<ProductData> = {}): ProductData {
  return {
    id: "01960000-0000-7000-8000-0000000000d1",
    name: "Soja",
    category: "grain",
    subcategory: "soybean",
    unit: "kilogram",
    package_grams: null,
    created_at: "2026-10-10T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aHarvest(overrides: Partial<HarvestData> = {}): HarvestData {
  return {
    id: "01960000-0000-7000-8000-0000000000f1",
    name: "Soja 2025/26",
    crop: "soybean",
    starts_on: "2025-09-01",
    ends_on: "2026-04-30",
    season: null,
    created_at: "2026-10-10T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aMovementLine(overrides: Partial<MovementLineData> = {}): MovementLineData {
  return {
    line: 1,
    company_id: "01960000-0000-7000-8000-0000000000c1",
    company_name: null,
    product_id: "01960000-0000-7000-8000-0000000000d1",
    product_name: "Soja",
    category: "grain",
    subcategory: "soybean",
    unit: "kilogram",
    owner_id: null,
    owner_name: null,
    harvest_id: "01960000-0000-7000-8000-0000000000f1",
    harvest_name: "Soja 2025/26",
    quantity: 12_000_000,
    cost: 0,
    ...overrides,
  };
}

export function aMovement(overrides: Partial<MovementData> = {}): MovementData {
  return {
    id: "01960000-0000-7000-8000-000000000101",
    company_id: "01960000-0000-7000-8000-0000000000c1",
    kind: "transfer",
    origin: "purchase",
    origin_id: "01960000-0000-7000-8000-000000000201",
    transfer_purpose: "purchase",
    reason: null,
    counterparty_id: null,
    counterparty_name: null,
    used_in_harvest_id: null,
    used_in_harvest_name: null,
    input_receipt_id: null,
    reversed_by_id: null,
    occurred_at: "2026-10-14T17:30:00Z",
    created_at: "2026-10-14T17:32:00Z",
    lines: [
      aMovementLine({
        line: 1,
        owner_id: "01960000-0000-7000-8000-0000000000b1",
        owner_name: "João da Silva",
        quantity: -12_000_000,
      }),
      aMovementLine({ line: 2 }),
    ],
    ...overrides,
  };
}

export function aStockBalance(overrides: Partial<StockBalanceData> = {}): StockBalanceData {
  return {
    company_id: "01960000-0000-7000-8000-0000000000c1",
    product_id: "01960000-0000-7000-8000-0000000000d1",
    product_name: "Soja",
    category: "grain",
    subcategory: "soybean",
    unit: "kilogram",
    owner_id: null,
    owner_name: null,
    harvest_id: "01960000-0000-7000-8000-0000000000f1",
    harvest_name: "Soja 2025/26",
    quantity: 12_500_000,
    negative: false,
    value: 0,
    average_cost: null,
    ...overrides,
  };
}

export function aScaleReviewSummary(tickets: Partial<ScaleReviewTicketIdsData> = {}): ScaleReviewSummaryData {
  const ids: ScaleReviewTicketIdsData = {
    removals: [],
    changes: [],
    reasons_pending: [],
    months_closed: [],
    awaiting_links: [],
    rejected: [],
    possible_duplicates: [],
    awaiting_approval: [],
    single_discounts: [],
    ...tickets,
  };
  return {
    can_decide: true,
    removals: ids.removals.length,
    changes: ids.changes.length,
    reasons_pending: ids.reasons_pending.length,
    months_closed: ids.months_closed.length,
    awaiting_links: ids.awaiting_links.length,
    rejected: ids.rejected.length,
    possible_duplicates: ids.possible_duplicates.length,
    awaiting_approval: ids.awaiting_approval.length,
    single_discounts: ids.single_discounts.length,
    ticket_ids: ids,
  };
}

export function aMember(overrides: Partial<MemberDetailsData> = {}): MemberDetailsData {
  const permissions = overrides.permissions ?? ["partner:read"];
  return {
    id: "01960000-0000-7000-8000-0000000000a2",
    user_id: "01960000-0000-7000-8000-000000000002",
    name: "Ana Pereira",
    email: "ana@fazenda.com.br",
    phone: "+5514999993333",
    role: "restricted",
    permissions,
    effective_permissions: permissions,
    created_at: "2026-10-11T09:00:00Z",
    ...overrides,
  };
}

export function anIntegrationKey(overrides: Partial<IntegrationKeyData> = {}): IntegrationKeyData {
  return {
    id: "01960000-0000-7000-8000-0000000000f1",
    name: "Automação da balança",
    last_four: "zA1b",
    permissions: ["ticket:read", "ticket:create"],
    created_by: "01960000-0000-7000-8000-000000000001",
    created_at: "2026-10-10T13:30:00Z",
    revoked_at: null,
    ...overrides,
  };
}

export function anIssue(overrides: Partial<IssueData> = {}): IssueData {
  return {
    status: "authorized",
    environment: "homologation",
    tax_rule_id: "01960000-0000-7000-8000-0000000000a9",
    tax_rule_name: "Venda de milho a produtor rural",
    cancellation: null,
    cancellation_pending_since: null,
    answers: [
      {
        step: "authorization",
        result: "authorized",
        code: "100",
        message: "Autorizado o uso da NF-e",
        reference: "135260000000001",
        answered_at: "2026-10-14T14:31:07Z",
      },
    ],
    ...overrides,
  };
}

type InvoicePreviewData = components["schemas"]["InvoicePreviewData"];

export function anInvoicePreview(overrides: Partial<InvoicePreviewData> = {}): InvoicePreviewData {
  return {
    operation: "issue",
    sale_id: "01960000-0000-7000-8000-0000000000c2",
    invoice_id: null,
    environment: "homologation",
    series: 1,
    expected_number: 12,
    buyer_id: "01960000-0000-7000-8000-0000000000b2",
    buyer_name: "Empresa B",
    recipient_document: {
      id: "01960000-0000-7000-8000-0000000000b3",
      unit_name: null,
      document: "52998224725",
    },
    tax_rule: { id: "01960000-0000-7000-8000-0000000000e2", name: "Venda dentro do estado" },
    document: {},
    notes: [],
    vehicles: [],
    document_sha256: "0".repeat(64),
    ...overrides,
  };
}

export function anInvoice(overrides: Partial<InvoiceDetailData> = {}): InvoiceDetailData {
  return {
    id: "01960000-0000-7000-8000-0000000000d9",
    direction: "issued",
    kind: "nfe",
    number: "12",
    series: "1",
    access_key: "35261011222333000181550010000000121000000120",
    issued_on: "2026-10-14",
    issuer_name: "Cerealista Boa Safra",
    issuer_document: "11222333000181",
    recipient_name: "Empresa B",
    recipient_document: "52998224725",
    operation: "sale",
    operation_id: "01960000-0000-7000-8000-0000000000e9",
    total: 7_800_000,
    files: [],
    issue: anIssue(),
    created_at: "2026-10-14T14:30:00Z",
    deleted_at: null,
    company_role: null,
    source: null,
    signature: null,
    retained_until: null,
    retention_ended: null,
    late_remark: null,
    duplicatas: null,
    corrections: [],
    link_suggestion: null,
    ticket: null,
    protocol: null,
    purge_on_removal: false,
    signature_kept_at: null,
    signature_kept_by: null,
    signature_kept_by_name: null,
    signature_problem: null,
    title: null,
    ...overrides,
  };
}

export function pageOf<T>(data: T[], perPage = 100) {
  return { data, meta: { page: 1, per_page: perPage, total: data.length } };
}

export function errorBody(code: string, message: string, field?: string) {
  return { error: { code, message, field: field ?? null } };
}
