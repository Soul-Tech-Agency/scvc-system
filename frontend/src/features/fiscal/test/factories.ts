import type { components } from "@/lib/api/schema";

type ProfileData = components["schemas"]["ProfileData"];
type TaxProfileData = components["schemas"]["TaxProfileData"];
type TaxRuleData = components["schemas"]["TaxRuleData"];
type PartnerTaxProfileData = components["schemas"]["PartnerTaxProfileData"];
type ProductTaxData = components["schemas"]["ProductTaxData"];

export const COMPANY_ID = "01960000-0000-7000-8000-0000000000c1";

export function aFiscalProfile(overrides: Partial<ProfileData> = {}): ProfileData {
  return {
    company_id: COMPANY_ID,
    document: "11222333000181",
    document_kind: "cnpj",
    legal_name: "Cerealista Boa Safra Ltda",
    trade_name: "Boa Safra",
    state_registration: "123456789",
    tax_regime: "normal",
    address: {
      zip: "18000000",
      street: "Rua das Flores",
      number: "100",
      complement: null,
      district: "Centro",
      state: "SP",
      city: "Sorocaba",
      city_code: "3552205",
    },
    environment: "homologation",
    series: 1,
    next_number: 13,
    next_production_number: null,
    next_number_locked: false,
    next_production_number_locked: false,
    payment_means: "15",
    certificate: { owner: "BOA SAFRA LTDA:11222333000181", expires_at: "2027-06-30T23:59:59Z" },
    updated_at: "2026-10-10T12:00:00Z",
    ...overrides,
  };
}

export function aTaxProfile(overrides: Partial<TaxProfileData> = {}): TaxProfileData {
  return {
    id: "01960000-0000-7000-8000-0000000000f1",
    name: "Produtor rural",
    system_key: "rural_producer",
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export const ruralProducer = aTaxProfile();
export const taxpayer = aTaxProfile({
  id: "01960000-0000-7000-8000-0000000000f2",
  name: "Empresa contribuinte do ICMS",
  system_key: "taxpayer",
});
export const nonTaxpayer = aTaxProfile({
  id: "01960000-0000-7000-8000-0000000000f3",
  name: "Não contribuinte",
  system_key: "non_taxpayer",
});
export const cooperative = aTaxProfile({
  id: "01960000-0000-7000-8000-0000000000f4",
  name: "Cooperativa",
  system_key: null,
});

export function aTaxRule(overrides: Partial<TaxRuleData> = {}): TaxRuleData {
  return {
    id: "01960000-0000-7000-8000-0000000000b1",
    name: "Venda a produtor rural dentro do estado",
    operation: "sale",
    profile_id: ruralProducer.id,
    profile_name: ruralProducer.name,
    destination: "in_state",
    ncm: null,
    nature: "Venda de produção do estabelecimento",
    cfop: "5101",
    taxes: {},
    additional_info: null,
    current_version: null,
    next_change_on: null,
    created_at: "2026-10-02T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aPartnerTaxProfile(overrides: Partial<PartnerTaxProfileData> = {}): PartnerTaxProfileData {
  return {
    partner_id: "01960000-0000-7000-8000-0000000000e1",
    partner_name: "Cooperativa Vale",
    partner_document: "11222333000181",
    state_registration: "987654321",
    profile_id: cooperative.id,
    profile_name: cooperative.name,
    source: "set",
    derived_profile_id: taxpayer.id,
    derived_profile_name: taxpayer.name,
    ...overrides,
  };
}

export function aProductTax(overrides: Partial<ProductTaxData> = {}): ProductTaxData {
  return {
    product_id: "01960000-0000-7000-8000-000000000101",
    product_name: "Soja",
    category: "grain",
    subcategory: "soybean",
    ncm: "12019000",
    unit: "KG",
    ...overrides,
  };
}

type PurchaseData = components["schemas"]["PurchaseData"];
type SaleData = components["schemas"]["SaleData"];
type TicketData = components["schemas"]["TicketData"];
type TicketParticipantData = components["schemas"]["TicketParticipantData"];

const NO_CONTRACT = {
  contract_id: null,
  contract_number: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_payment_modality: null,
  contract_premium: null,
  contract_price_per_sack: null,
  contract_pricing: null,
  contract_quantity: null,
};

const NO_TITLE = {
  title_amount: null,
  title_description: null,
  title_has_settlements: null,
  title_id: null,
  title_installments_count: null,
  title_next_due_on: null,
  title_overdue: null,
  title_status: null,
};

export function aPurchase(overrides: Partial<PurchaseData> = {}): PurchaseData {
  return {
    ...NO_CONTRACT,
    ...NO_TITLE,
    commission: null,
    id: "01960000-0000-7000-8000-000000000201",
    created_at: "2026-10-12T12:00:00Z",
    harvest_id: null,
    harvest_name: null,
    items: [],
    producer_id: "01960000-0000-7000-8000-000000000301",
    producer_name: "Ana",
    product_id: "01960000-0000-7000-8000-000000000101",
    product_name: "Soja",
    purchased_on: "2026-10-12",
    purchased_at: null,
    quantity: 12_000_000,
    rejection_code: null,
    spot_price: null,
    status: "priced",
    stock_movement_id: null,
    value: 2_196_000,
    gross_value: 2_196_000,
    withheld_value: 0,
    net_value: 2_196_000,
    withholdings: [],
    competence: `${(overrides.purchased_on ?? "2026-10-12").slice(0, 7)}-01`,
    competence_pending: null,
    competence_source: "purchased_on",
    competence_pending_reason: null,
    competence_warnings: [],
    withholding_reason: null,
    producer_note: null,
    ...overrides,
  };
}

export function aSale(overrides: Partial<SaleData> = {}): SaleData {
  return {
    ...NO_CONTRACT,
    ...NO_TITLE,
    commission: null,
    id: "01960000-0000-7000-8000-000000000401",
    buyer_id: "01960000-0000-7000-8000-000000000501",
    buyer_name: "Empresa B",
    created_at: "2026-10-12T12:00:00Z",
    harvest_id: null,
    harvest_name: null,
    items: [],
    movement_id: "01960000-0000-7000-8000-000000000601",
    movement_kind: "exit",
    price_per_sack: 6_500,
    product_id: "01960000-0000-7000-8000-000000000101",
    product_name: "Milho",
    quantity: 27_000_000,
    sold_on: "2026-10-12",
    status: "priced",
    ticket_id: null,
    ticket_scale_code: null,
    unpriced_quantity: 0,
    value: 2_925_000,
    allocations: [],
    unallocated_quantity: 0,
    version: 1,
    ...overrides,
  };
}

export const BUYER_ID = "01960000-0000-7000-8000-000000000501";

export function aTicketParticipant(overrides: Partial<TicketParticipantData> = {}): TicketParticipantData {
  return {
    alias_id: "01960000-0000-7000-8000-000000000701",
    external_id: "7",
    name: "COMPRADOR",
    own_stock: false,
    partner_id: BUYER_ID,
    partner_name: "Comprador Exemplo",
    partner_type: "customer",
    ...overrides,
  };
}

export function anExitTicket(overrides: Partial<TicketData> = {}): TicketData {
  return {
    id: "01960000-0000-7000-8000-000000000801",
    alerted_at: null,
    closed_month: null,
    corrected: false,
    corrections: [],
    created_at: "2026-10-30T13:00:00Z",
    deleted_at: null,
    direction: "outbound",
    discount_weight_kg: "0",
    discounts: [],
    do_not_post: null,
    external_id: "9001",
    final_weight_kg: "30000",
    first_weighing_at: "2026-10-30T12:00:00Z",
    gross_weight_kg: 45_000,
    harvest_id: null,
    harvest_name: null,
    manual: null,
    net_weight_kg: 30_000,
    origin: "scale",
    participants: [aTicketParticipant()],
    product: null,
    scale_change: null,
    scale_code: "48301",
    scale_id: "01960000-0000-7000-8000-000000000901",
    scale_name: "Balança 1",
    scale_removal: null,
    scale_responsible_name: null,
    scale_responsible_user_id: null,
    second_weighing_at: "2026-10-30T13:00:00Z",
    stock_movement_id: null,
    stock_negative_balance: null,
    stock_rejection: null,
    stock_rejection_title_id: null,
    stock_status: "posted",
    stock_weight_kg: "30000",
    tare_weight_kg: 15_000,
    third_party: false,
    tractor_plate: null,
    trailer_plates: [],
    ...overrides,
  };
}
