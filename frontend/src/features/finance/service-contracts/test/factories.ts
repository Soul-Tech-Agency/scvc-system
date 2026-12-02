import type {
  ShortfallCharge,
  ServiceContract,
  ServiceStatement,
  ServiceTicketLink,
  StatementItem,
  StatementPreview,
  TicketSummary,
} from "../api/types";

export const SACK = 60_000;
export const CONTRACT_ID = "01960000-0000-7000-8000-0000000000e1";
export const PARTNER_ID = "01960000-0000-7000-8000-0000000000e2";
export const PRODUCT_ID = "01960000-0000-7000-8000-0000000000e3";
export const HARVEST_ID = "01960000-0000-7000-8000-0000000000e4";
export const STATEMENT_ID = "01960000-0000-7000-8000-0000000000e5";
export const TITLE_ID = "01960000-0000-7000-8000-0000000000e6";
export const CATEGORY_ID = "01960000-0000-7000-8000-0000000000e7";

export function aServiceContract(overrides: Partial<ServiceContract> = {}): ServiceContract {
  return {
    id: CONTRACT_ID,
    label: "Contrato de prestação de serviço",
    number: "001/2026",
    partner_id: PARTNER_ID,
    partner_name: "Porto Cereais",
    product_id: PRODUCT_ID,
    product_name: "Soja",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    delivery_from: "2026-11-01",
    delivery_until: "2026-12-31",
    estimated_quantity: 5000 * SACK,
    billing_basis: "net_before_discounts",
    payment_modality: "term",
    payment_term_days: 30,
    payment_due_on: null,
    lines: [
      { service_type: "cleaning", pricing: "per_sack", price: 150, base_moisture: null },
      { service_type: "drying", pricing: "per_sack_per_moisture_point", price: 100, base_moisture: "14" },
    ],
    figures: { billed_amount: 180_000, billed_grams: 1200 * SACK, open: 180_000, received: 0, progress: "0.24" },
    notes: null,
    signed: false,
    status: "open",
    closed_at: null,
    created_at: "2026-11-01T12:00:00Z",
    deleted_at: null,
    version: 3,
    waiver_balance: {
      measured_quantity: 1500 * SACK,
      waived_quantity: 1280 * SACK,
      remaining_quantity: 220 * SACK,
      until: "2026-12-30",
    },
    pending_shortfall_charges: 0,
    attachments: [],
    flagged_tickets: [],
    flagged_truncated: false,
    ...overrides,
  };
}

export function aTicket(overrides: Partial<TicketSummary> = {}): TicketSummary {
  return {
    id: "01960000-0000-7000-8000-000000000101",
    scale_code: "48213",
    second_weighing_at: "2026-11-12T12:41:00Z",
    net_weight_kg: 30_120,
    final_weight_grams: 29_580_000,
    moisture_values: ["18.5"],
    ...overrides,
  };
}

export function aLink(overrides: Partial<ServiceTicketLink> = {}): ServiceTicketLink {
  const ticket = overrides.ticket === undefined ? aTicket() : overrides.ticket;
  return {
    id: `link-${ticket?.id ?? "x"}`,
    ticket_id: ticket?.id ?? "01960000-0000-7000-8000-000000000199",
    ticket,
    statement_id: null,
    changed_after_billing: false,
    created_at: "2026-11-13T12:00:00Z",
    ...overrides,
  };
}

export function anItem(overrides: Partial<StatementItem> = {}): StatementItem {
  return {
    ticket_id: "01960000-0000-7000-8000-000000000101",
    scale_code: "48213",
    second_weighing_at: "2026-11-12T12:41:00Z",
    service_type: "cleaning",
    pricing: "per_sack",
    price: 150,
    base_moisture: null,
    basis_weight_grams: 30_120_000,
    measured_moisture: null,
    moisture_points: null,
    value: 75_300,
    ...overrides,
  };
}

export function aPreview(overrides: Partial<StatementPreview> = {}): StatementPreview {
  return {
    contract_version: 3,
    billable_ticket_ids: ["01960000-0000-7000-8000-000000000101"],
    items: [
      anItem(),
      anItem({
        service_type: "drying",
        pricing: "per_sack_per_moisture_point",
        price: 100,
        base_moisture: "14",
        measured_moisture: "18.5",
        moisture_points: "4.5",
        value: 225_900,
      }),
    ],
    flagged: [],
    total: 301_200,
    truncated: false,
    ...overrides,
  };
}

export function aStatement(overrides: Partial<ServiceStatement> = {}): ServiceStatement {
  const preview = aPreview();
  return {
    id: STATEMENT_ID,
    service_contract_id: CONTRACT_ID,
    partner_id: PARTNER_ID,
    category_id: CATEGORY_ID,
    issued_on: "2026-11-24",
    items: preview.items,
    total: preview.total,
    received_amount: 0,
    status: "confirmed",
    reversed_at: null,
    created_at: "2026-11-24T15:00:00Z",
    title_id: TITLE_ID,
    title_amount: preview.total,
    title_description: "Prestação de serviço de Soja em 24/11/2026",
    title_has_settlements: false,
    title_installments_count: 1,
    title_next_due_on: "2026-12-24",
    title_overdue: false,
    title_status: "open",
    ...overrides,
  };
}

export function aShortfallCharge(overrides: Partial<ShortfallCharge> = {}): ShortfallCharge {
  return {
    id: "01960000-0000-7000-8000-000000000901",
    service_contract_id: CONTRACT_ID,
    service_contract_number: "001/2026",
    partner_id: PARTNER_ID,
    partner_name: "Porto Cereais",
    product_id: PRODUCT_ID,
    product_name: "Soja",
    ticket_id: "01960000-0000-7000-8000-000000000101",
    ticket_scale_code: "48240",
    origin: "ticket_unlinked",
    quantity: 30 * SACK,
    original_quantity: 30 * SACK,
    reduced: false,
    fee_per_sack: 300,
    value: 9_000,
    status: "pending",
    reason: null,
    cancel_cause: null,
    created_at: "2026-12-02T13:00:00Z",
    created_by: "01960000-0000-7000-8000-000000000031",
    created_by_name: "Ana Souza",
    decided_at: null,
    decided_by: null,
    decided_by_name: null,
    due_on: null,
    proposed_due_on: "2026-12-09",
    version: 1,
    title_id: null,
    title_amount: null,
    title_description: null,
    title_has_settlements: null,
    title_installments_count: null,
    title_next_due_on: null,
    title_overdue: null,
    title_status: null,
    ...overrides,
  };
}
