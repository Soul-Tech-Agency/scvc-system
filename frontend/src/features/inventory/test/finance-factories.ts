import type { components } from "@/lib/api/schema";

type TitleSummaryData = components["schemas"]["TitleSummaryData"];
type ContractSummaryData = components["schemas"]["ContractSummaryData"];
type PurchaseData = components["schemas"]["PurchaseData"];
type InputPurchaseData = components["schemas"]["InputPurchaseData"];
type SaleData = components["schemas"]["SaleData"];
type SaleItemData = components["schemas"]["SaleItemData"];
type TitleDetailData = components["schemas"]["TitleWithPaymentAccountData"];
type SettingsData = components["schemas"]["SettingsData"];

export const TITLE_ID = "01960000-0000-7000-8000-000000000301";

const noContract: ContractSummaryData = {
  contract_id: null,
  contract_kind: null,
  contract_number: null,
  contract_partner_name: null,
  contract_payment_modality: null,
  contract_premium: null,
  contract_price_per_sack: null,
  contract_pricing: null,
  contract_quantity: null,
};

export function aTitleSummary(overrides: Partial<TitleSummaryData> = {}): TitleSummaryData {
  return {
    title_id: TITLE_ID,
    title_amount: 21_960_000,
    title_description: "Compra de Soja",
    title_has_settlements: false,
    title_installments_count: 1,
    title_next_due_on: "2026-11-14",
    title_overdue: false,
    title_status: "open",
    ...overrides,
  };
}

export function aPurchase(overrides: Partial<PurchaseData> = {}): PurchaseData {
  return {
    ...noContract,
    ...aTitleSummary(),
    commission: null,
    id: "01960000-0000-7000-8000-000000000201",
    created_at: "2026-10-14T17:32:00Z",
    harvest_id: "01960000-0000-7000-8000-0000000000d1",
    harvest_name: "Soja 2025/26",
    items: [],
    producer_id: "01960000-0000-7000-8000-0000000000b1",
    producer_name: "João da Silva",
    product_id: "01960000-0000-7000-8000-0000000000e1",
    product_name: "Soja",
    purchased_on: "2026-10-14",
    purchased_at: null,
    quantity: 12_000_000,
    rejection_code: null,
    spot_price: null,
    status: "registered",
    stock_movement_id: "01960000-0000-7000-8000-000000000101",
    value: 21_960_000,
    gross_value: 21_960_000,
    withheld_value: 0,
    net_value: 21_960_000,
    withholdings: [],
    competence: `${(overrides.purchased_on ?? "2026-10-14").slice(0, 7)}-01`,
    competence_pending: null,
    competence_source: "purchased_on",
    competence_pending_reason: null,
    competence_warnings: [],
    withholding_reason: null,
    producer_note: null,
    ...overrides,
  };
}

export function anInputPurchase(overrides: Partial<InputPurchaseData> = {}): InputPurchaseData {
  return {
    ...aTitleSummary({ title_description: "Compra de insumos" }),
    id: "ip1",
    category_id: "01960000-0000-7000-8000-0000000000f1",
    category_name: "Insumos",
    barter_contract_id: null,
    created_at: "2026-10-14T17:32:00Z",
    freight_id: null,
    freight_value: null,
    invoice_number: null,
    items: [],
    purchased_on: "2026-10-14",
    status: "registered",
    supplier_id: "01960000-0000-7000-8000-0000000000b2",
    supplier_name: "Agro Insumos",
    total: 1_100_000,
    purchase_request_id: null,
    purchase_request_number: null,
    ...overrides,
  };
}

export function aSaleItem(overrides: Partial<SaleItemData> = {}): SaleItemData {
  return {
    board_price: null,
    board_price_effective_at: null,
    board_price_id: null,
    fixation_fixed_on: null,
    fixation_id: null,
    fixation_receivable_amount: null,
    fixation_receivable_id: null,
    fixation_receivable_status: null,
    price_per_sack: 13_500,
    quantity: 3_000_000,
    value: 675_000,
    ...overrides,
  };
}

export function aSale(overrides: Partial<SaleData> = {}): SaleData {
  return {
    ...noContract,
    ...aTitleSummary({ title_description: "Venda de Soja" }),
    commission: null,
    id: "01960000-0000-7000-8000-000000000401",
    buyer_id: "pj",
    buyer_name: "João da Silva",
    created_at: "2026-10-14T17:32:00Z",
    harvest_id: "01960000-0000-7000-8000-0000000000d1",
    harvest_name: "Soja 2025/26",
    items: [aSaleItem()],
    movement_id: "m4",
    movement_kind: "transfer",
    price_per_sack: 13_500,
    product_id: "01960000-0000-7000-8000-0000000000e1",
    product_name: "Soja",
    quantity: 3_000_000,
    sold_on: "2026-10-14",
    status: "priced",
    ticket_id: null,
    ticket_scale_code: null,
    unpriced_quantity: 0,
    value: 675_000,
    allocations: [],
    unallocated_quantity: 0,
    version: 1,
    ...overrides,
  };
}

export function aTitle(overrides: Partial<TitleDetailData> = {}): TitleDetailData {
  return {
    id: TITLE_ID,
    amount: 21_960_000,
    category_id: "01960000-0000-7000-8000-0000000000f2",
    category_name: "Compra de grãos",
    category_system_key: null,
    created_at: "2026-10-14T17:32:00Z",
    deleted_at: null,
    description: "Compra de Soja",
    has_settlements: true,
    planting_id: null,
    planting_name: null,
    machine_id: null,
    machine_name: null,
    installments: [],
    kind: "payable",
    next_due_on: "2026-11-14",
    open_amount: 10_980_000,
    origin: "purchase",
    origin_id: "01960000-0000-7000-8000-000000000201",
    origin_sale_id: null,
    origin_status: "registered",
    overdue: false,
    partner_id: "01960000-0000-7000-8000-0000000000b1",
    partner_name: "João da Silva",
    settled_amount: 10_980_000,
    status: "partial",
    version: 1,
    settlements: [],
    partner_payment_account: null,
    shareholder_mark: null,
    counterpart_company_name: null,
    intercompany_payment_id: null,
    documents_count: null,
    documents_restricted: false,
    indicators: { missing_invoice: false, missing_receipt: false, receipt_mismatch: false },
    payroll: false,
    not_charged_amount: 0,
    reversed_amount: 0,
    not_charged: [],
    purchase_request_id: null,
    purchase_request_number: null,
    can_encontro: false,
    encontros: [],
    ...overrides,
  };
}

export function financeSettings(overrides: Partial<SettingsData> = {}): SettingsData {
  return {
    shareholder_withdrawals_fee_free: false,
    drying_cleaning_fee_per_sack: null,
    withdrawal_markup_per_sack: 1_000,
    shareholders: [],
    buyer_payment_business_days: null,
    producer_payment_business_days: null,
    shortfall_charge_term_business_days: null,
    ...overrides,
  };
}
