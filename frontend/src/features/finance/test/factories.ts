import type { components } from "@/lib/api/schema";
import { pageOf } from "@/test/factories";

import type { AccountDetailData, VersionedTransaction } from "../api/correction-contract";

type CardData = components["schemas"]["CardData"];
type AccountData = components["schemas"]["AccountData"];
type CategoryData = components["schemas"]["CategoryData"];
type SettingsData = components["schemas"]["SettingsData"];
type TitleDetailData = components["schemas"]["TitleWithPaymentAccountData"];
type InstallmentData = components["schemas"]["InstallmentData"];
type SettlementData = components["schemas"]["SettlementData"];
type FreightData = components["schemas"]["FreightData"];
type InputPurchaseData = components["schemas"]["InputPurchaseData"];
type InputPurchaseItemData = components["schemas"]["InputPurchaseItemData"];
type TicketData = components["schemas"]["TicketData"];
type BoardPriceData = components["schemas"]["BoardPriceData"];
type ContractData = components["schemas"]["ContractData"];
type FixationData = components["schemas"]["FixationData"];
type ContractLinkData = components["schemas"]["ContractLinkData"];
type LinkedContractData = components["schemas"]["LinkedContractData"];
type PurchaseData = components["schemas"]["PurchaseData"];
type SaleData = components["schemas"]["SaleData"];
type SaleAllocationData = components["schemas"]["SaleAllocationData"];
type SuggestionCandidateData = components["schemas"]["SuggestionCandidateData"];
type WithdrawalData = components["schemas"]["WithdrawalData"];
type ContractBrokerageData = components["schemas"]["ContractBrokerageData"];
type CommissionData = components["schemas"]["CommissionData"];
type BrokerDebitData = components["schemas"]["BrokerDebitData"];
type BrokerDebitDetailData = components["schemas"]["BrokerDebitDetailData"];
type QualityItemData = components["schemas"]["QualityItemData"];

export const BROKER_ID = "01960000-0000-7000-8000-0000000000b9";
export const BROKERAGE_ID = "01960000-0000-7000-8000-0000000004a1";
export const COMMISSION_ID = "01960000-0000-7000-8000-0000000004b1";
export const BROKER_TITLE_ID = "01960000-0000-7000-8000-0000000004c1";
export const BROKER_DEBIT_ID = "01960000-0000-7000-8000-0000000004d1";

export function aBrokerage(overrides: Partial<ContractBrokerageData> = {}): ContractBrokerageData {
  return {
    id: BROKERAGE_ID,
    broker_id: BROKER_ID,
    broker_name: "Valdemar",
    rate: { kind: "per_sack", value: 10 },
    on_net: false,
    due_on: "2026-06-30",
    commissions_total: 9_575,
    title_id: BROKER_TITLE_ID,
    title_status: "open",
    title_amount: 9_575,
    title_has_settlements: false,
    ...overrides,
  };
}

export function aQualityItem(overrides: Partial<QualityItemData> = {}): QualityItemData {
  return {
    position: 1,
    name: "Umidade",
    limit: { kind: "maximum", value: "14", unit: "percent", allowed: null, text: null },
    ...overrides,
  };
}

export function aCommission(overrides: Partial<CommissionData> = {}): CommissionData {
  return {
    id: COMMISSION_ID,
    brokerage_id: BROKERAGE_ID,
    contract_id: "01960000-0000-7000-8000-0000000002a2",
    contract_number: "004/2026",
    contract_kind: "sale",
    contract_partner_name: "Empresa B",
    product_name: "Soja",
    harvest_name: "Soja 2025/26",
    broker_id: BROKER_ID,
    broker_name: "Valdemar",
    origin: "sale",
    origin_id: "01960000-0000-7000-8000-0000000002f1",
    origin_sale_id: null,
    earned_on: "2026-03-12",
    rate: { kind: "per_sack", value: 10 },
    value: 5_000,
    open_amount: 5_000,
    status: "earned",
    due_on: "2026-06-30",
    title_id: BROKER_TITLE_ID,
    title_status: "open",
    ...overrides,
  };
}

export function aBrokerDebit(overrides: Partial<BrokerDebitData> = {}): BrokerDebitData {
  return {
    id: BROKER_DEBIT_ID,
    version: 1,
    status: "waiting",
    broker_id: BROKER_ID,
    broker_name: "João",
    contract_id: "01960000-0000-7000-8000-0000000002a2",
    contract_number: "004/2026",
    contract_kind: "sale",
    contract_partner_name: "Empresa B",
    product_name: "Soja",
    harvest_name: "Soja 2025/26",
    sale_id: "01960000-0000-7000-8000-0000000002f1",
    sold_on: "2026-03-12",
    quantity: 30_000_000,
    undone_on: "2026-03-20",
    undone_reason: "sale_canceled",
    commission_amount: 5_000,
    proposed_amount: 4_000,
    amount: 4_000,
    last_change: null,
    decided_at: null,
    decided_by_name: null,
    decline_reason: null,
    title_id: null,
    title_amount: null,
    title_open_amount: null,
    ...overrides,
  };
}

export function aBrokerDebitDetail(overrides: Partial<BrokerDebitDetailData> = {}): BrokerDebitDetailData {
  return {
    ...aBrokerDebit(),
    events: [
      { kind: "proposed", cause: null, amount_before: 0, amount_after: 4_000, by_name: null, at: "2026-03-20T14:10:00Z" },
    ],
    ...overrides,
  };
}

export const ACCOUNT_ID = "01960000-0000-7000-8000-0000000000f1";
export const CASH_ID = "01960000-0000-7000-8000-0000000000f2";
export const EXPENSE_ID = "01960000-0000-7000-8000-0000000000e1";
export const INCOME_ID = "01960000-0000-7000-8000-0000000000e2";

export const ACCOUNT_TOTALS = { balance: 0, cards_owed: 0 };

export function anAccount(overrides: Partial<AccountData> = {}): AccountData {
  return {
    id: ACCOUNT_ID,
    name: "Sicredi Principal",
    kind: "bank",
    bank: { bank_code: "748", branch: "0101", number: "12345-6" },
    opening_balance: 10_000_000,
    opening_on: "2026-10-01",
    balance: 12_000_000,
    has_transactions: true,
    has_bills: false,
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    statement_mode: "with_statement",
    first_close_month: null,
    last_closed_month: null,
    close_settings_version: 0,
    ...overrides,
  };
}

export function anAccountDetail(
  account: AccountData = anAccount(),
  firstTransactionOn: string | null = null,
): AccountDetailData {
  return { ...account, first_transaction_on: firstTransactionOn };
}

export function aCashBox(overrides: Partial<AccountData> = {}): AccountData {
  return anAccount({
    id: CASH_ID,
    name: "Caixa da balança",
    kind: "cash",
    bank: null,
    opening_balance: 1_320_000,
    balance: 1_320_000,
    has_transactions: false,
    ...overrides,
  });
}

export const CARD_ID = "01960000-0000-7000-8000-0000000000c4";

export function aCard(overrides: Partial<AccountData> = {}): AccountData {
  return anAccount({
    id: CARD_ID,
    name: "Cartão Corporativo",
    kind: "card",
    bank: null,
    opening_balance: 0,
    balance: -350_000,
    has_transactions: false,
    ...overrides,
  });
}

export const DEBIT_CARD_ID = "01960000-0000-7000-8000-0000000000c5";

export function aDebitCard(overrides: Partial<CardData> = {}): CardData {
  return {
    id: DEBIT_CARD_ID,
    kind: "debit",
    name: "Cartão da oficina",
    brand: "Bandeira Exemplo",
    last_digits: "0042",
    bank_account_id: ACCOUNT_ID,
    bank_account_name: "Sicredi Principal",
    version: 0,
    credit: null,
    ...overrides,
  };
}

export const CREDIT_CARD_ID = "01960000-0000-7000-8000-0000000000c6";
export const CARD_BILL_ID = "01960000-0000-7000-8000-0000000000c7";

export function aCardAccountPreview(
  overrides: Partial<components["schemas"]["CardAccountPreviewData"]> = {},
): components["schemas"]["CardAccountPreviewData"] {
  return {
    account_id: CARD_ID,
    name: "Cartão da fazenda",
    answer: null,
    balance: -40_000,
    conversion: null,
    dashboard_cards: 0,
    last_closed_month: "2026-09",
    movements: 5,
    opening_on: "2026-01-01",
    payments: { amount: 40_000, count: 2 },
    purchases: { amount: 50_000, count: 3 },
    starting_debt: 30_000,
    starts_on: "2026-10-01",
    undecided: { amount: 0, count: 0 },
    undecided_movements: [],
    ...overrides,
  };
}

export function aCardAccountConversion(
  overrides: Partial<components["schemas"]["CardAccountConversionData"]> = {},
): components["schemas"]["CardAccountConversionData"] {
  return {
    accounts_balance_after: 1_000_000,
    bills: [
      {
        month: "2026-10",
        closes_on: "2026-10-20",
        due_on: "2026-10-30",
        credit_in: 0,
        credit_out: 0,
        total: 30_000,
        paid: 30_000,
        open_amount: 0,
      },
      {
        month: "2026-11",
        closes_on: "2026-11-20",
        due_on: "2026-11-30",
        credit_in: 0,
        credit_out: 0,
        total: 50_000,
        paid: 10_000,
        open_amount: 40_000,
      },
    ],
    blockers: [],
    convertible: true,
    credit_left: 0,
    difference: 0,
    entries: 4,
    open_amount: 40_000,
    open_payables_after: 540_000,
    payments: [
      {
        amount: 30_000,
        bill_month: "2026-10",
        paid_on: "2026-10-28",
        transaction_id: "01960000-0000-7000-8000-0000000000e1",
      },
      {
        amount: 10_000,
        bill_month: "2026-11",
        paid_on: "2026-11-28",
        transaction_id: "01960000-0000-7000-8000-0000000000e2",
      },
    ],
    ...overrides,
  };
}

export function cardAccountsPreviewOf(accounts: components["schemas"]["CardAccountPreviewData"][]) {
  return { data: { accounts, accounts_balance: 960_000, open_payables: 500_000 } };
}

export function aCardBill(overrides: Partial<components["schemas"]["CardBillData"]> = {}) {
  return {
    id: CARD_BILL_ID,
    card_id: CREDIT_CARD_ID,
    card_name: "Cartão Exemplo",
    closes_on: "2026-10-25",
    due_on: "2026-11-05",
    state: "open",
    total: 100_000,
    credit_in: 0,
    paid: 0,
    taken: 0,
    open_amount: 100_000,
    ...overrides,
  };
}

export function aCardBillLine(overrides: Partial<components["schemas"]["CardBillLineData"]> = {}) {
  return {
    entry_id: "01960000-0000-7000-8000-0000000000c9",
    kind: "purchase",
    description: "Energia",
    amount: 100_000,
    installment: 1,
    installments: 1,
    occurred_on: "2026-10-10",
    reversed: false,
    settlement_id: (overrides.kind ?? "purchase") === "purchase" ? SETTLEMENT_ID : null,
    title_id: null,
    shift: 0,
    payroll: false,
    ...overrides,
  };
}

export function aCardBillPayment(overrides: Partial<components["schemas"]["CardBillPaymentData"]> = {}) {
  return {
    id: "01960000-0000-7000-8000-0000000000ca",
    account_id: ACCOUNT_ID,
    account_name: "Sicredi Principal",
    amount: 40_000,
    interest: 0,
    paid_on: "2026-11-04",
    missing_receipt: false,
    documents_restricted: false,
    reversed: false,
    ...overrides,
  };
}

export function aCreditCard(
  overrides: Partial<CardData> = {},
  credit: Partial<components["schemas"]["CreditData"]> = {},
): CardData {
  return aDebitCard({
    id: CREDIT_CARD_ID,
    kind: "credit",
    name: "Cartão Exemplo",
    credit: {
      account_id: CARD_ID,
      closing_day: 25,
      due_day: 5,
      limit: 500_000,
      available: 350_000,
      owed: 150_000,
      credit: 0,
      current_bill: aCardBill(),
      ...credit,
    },
    ...overrides,
  });
}

export function aTransaction(overrides: Partial<VersionedTransaction> = {}): VersionedTransaction {
  return {
    id: "01960000-0000-7000-8000-0000000000d1",
    account_id: ACCOUNT_ID,
    account_name: "Sicredi Principal",
    direction: "out",
    amount: 3_800,
    occurred_on: "2026-10-09",
    description: "Tarifa bancária",
    origin: "manual",
    intercompany: null,
    origin_id: null,
    category_id: EXPENSE_ID,
    category_name: "Outras despesas",
    counterpart_account_id: null,
    counterpart_account_name: null,
    card: null,
    title_id: null,
    planting_id: null,
    planting_name: null,
    balance_after: 11_996_200,
    created_at: "2026-10-09T12:00:00Z",
    deleted_at: null,
    version: 0,
    ...overrides,
  };
}

export function aCategory(overrides: Partial<CategoryData> = {}): CategoryData {
  return {
    id: EXPENSE_ID,
    name: "Energia",
    kind: "expense",
    system_key: null,
    is_payroll: false,
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function someSettings(overrides: Partial<SettingsData> = {}): SettingsData {
  return {
    shareholder_withdrawals_fee_free: false,
    drying_cleaning_fee_per_sack: 300,
    withdrawal_markup_per_sack: 1_000,
    shareholders: [],
    buyer_payment_business_days: null,
    producer_payment_business_days: null,
    shortfall_charge_term_business_days: null,
    ...overrides,
  };
}

export const TITLE_ID = "01960000-0000-7000-8000-0000000001a1";
export const PARTNER_ID = "01960000-0000-7000-8000-0000000000b1";
export const SETTLEMENT_ID = "01960000-0000-7000-8000-0000000001b1";
export const FREIGHT_ID = "01960000-0000-7000-8000-0000000001c1";
export const INPUT_PURCHASE_ID = "01960000-0000-7000-8000-0000000001d1";
export const TICKET_ID = "01960000-0000-7000-8000-0000000001e1";
export const REQUEST_EXPENSE = {
  purchase_request_id: "01960000-0000-7000-8000-0000000001f1",
  purchase_request_number: "012/2026",
};
export const CARRIER_ID = "01960000-0000-7000-8000-0000000000b2";
export const DIESEL_ID = "01960000-0000-7000-8000-0000000000d2";

export function anInstallment(overrides: Partial<InstallmentData> = {}): InstallmentData {
  return {
    number: 1,
    due_on: "2026-11-02",
    amount: 184_000,
    settled: 0,
    open: 184_000,
    status: "open",
    overdue: false,
    settled_money: 0,
    not_charged: 0,
    reversed: 0,
    ...overrides,
  };
}

export function aTitle(overrides: Partial<TitleDetailData> = {}): TitleDetailData {
  return {
    id: TITLE_ID,
    kind: "payable",
    description: "Energia de setembro",
    partner_id: PARTNER_ID,
    partner_name: "CPFL",
    category_id: EXPENSE_ID,
    category_name: "Energia",
    category_system_key: null,
    origin: "manual",
    origin_id: null,
    origin_sale_id: null,
    origin_status: null,
    amount: 184_000,
    settled_amount: 0,
    open_amount: 184_000,
    status: "open",
    overdue: false,
    has_settlements: false,
    planting_id: null,
    planting_name: null,
    machine_id: null,
    machine_name: null,
    next_due_on: "2026-11-02",
    version: 3,
    installments: [anInstallment()],
    settlements: [],
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    documents_count: null,
    documents_restricted: false,
    indicators: { missing_invoice: false, missing_receipt: false, receipt_mismatch: false },
    payroll: false,
    partner_payment_account: null,
    shareholder_mark: null,
    counterpart_company_name: null,
    intercompany_payment_id: null,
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

export function aSettlement(overrides: Partial<SettlementData> = {}): SettlementData {
  return {
    id: SETTLEMENT_ID,
    title_id: TITLE_ID,
    installment_number: 1,
    account_id: ACCOUNT_ID,
    account_name: "Sicredi Principal",
    card: null,
    bills: [],
    amount: 1_098_000,
    interest: 0,
    discount: 0,
    net: 1_098_000,
    settled_on: "2026-11-13",
    created_at: "2026-11-13T12:00:00Z",
    deleted_at: null,
    kind: "payment",
    offset: null,
    intercompany: null,
    not_charged: false,
    offset_id: null,
    offset_purpose: null,
    ...overrides,
  };
}

const NO_TITLE = {
  title_id: null,
  title_description: null,
  title_amount: null,
  title_status: null,
  title_overdue: null,
  title_next_due_on: null,
  title_installments_count: null,
  title_has_settlements: null,
};

export function aFreight(overrides: Partial<FreightData> = {}): FreightData {
  return {
    id: FREIGHT_ID,
    ticket_id: TICKET_ID,
    ticket_scale_code: "48213",
    carrier_id: CARRIER_ID,
    carrier_name: "Transp. Alfa",
    terms: "cif",
    company_pays: true,
    payment: { method: "per_ton", rate: 30_000, measure: "18", value: 540_000, due_on: "2026-11-20" },
    informed_value: null,
    created_at: "2026-10-14T13:00:00Z",
    deleted_at: null,
    ...NO_TITLE,
    title_id: TITLE_ID,
    title_description: "Frete do ticket 48213",
    title_amount: 540_000,
    title_status: "open",
    title_overdue: false,
    title_next_due_on: "2026-11-20",
    title_installments_count: 1,
    title_has_settlements: false,
    ...overrides,
  };
}

export function anInputPurchaseItem(overrides: Partial<InputPurchaseItemData> = {}): InputPurchaseItemData {
  return {
    product_id: DIESEL_ID,
    product_name: "Diesel S10",
    product_category: "fuel",
    product_subcategory: "diesel_s10",
    product_unit: "liter",
    package_grams: null,
    quantity: 2_000_000,
    cost: 1_200_000,
    stock_cost: overrides.cost ?? 1_200_000,
    ...overrides,
  };
}

export function anInputPurchase(overrides: Partial<InputPurchaseData> = {}): InputPurchaseData {
  return {
    id: INPUT_PURCHASE_ID,
    supplier_id: PARTNER_ID,
    supplier_name: "Posto Boa Estrada",
    invoice_number: "123456",
    purchased_on: "2026-10-14",
    category_id: EXPENSE_ID,
    category_name: "Combustível",
    status: "registered",
    total: 1_200_000,
    freight_value: null,
    freight_id: null,
    items: [anInputPurchaseItem()],
    created_at: "2026-10-14T12:00:00Z",
    barter_contract_id: null,
    ...NO_TITLE,
    title_id: TITLE_ID,
    title_description: "Compra de insumos (NF 123456) em 14/10/2026",
    title_amount: 1_200_000,
    title_status: "open",
    title_overdue: false,
    title_next_due_on: "2026-10-14",
    title_installments_count: 1,
    title_has_settlements: false,
    purchase_request_id: null,
    purchase_request_number: null,
    ...overrides,
  };
}

export function aTicket(overrides: Partial<TicketData> = {}): TicketData {
  return {
    stock_negative_balance: null,
    scale_removal: null,
    scale_change: null,
    do_not_post: null,
    id: TICKET_ID,
    alerted_at: null,
    corrected: false,
    corrections: [],
    created_at: "2026-10-14T13:00:00Z",
    deleted_at: null,
    direction: "outbound",
    discount_weight_kg: "0",
    discounts: [],
    external_id: "9001",
    final_weight_kg: "18000",
    first_weighing_at: "2026-10-14T12:00:00Z",
    gross_weight_kg: 33_000,
    harvest_id: null,
    harvest_name: null,
    net_weight_kg: 18_000,
    participants: [
      {
        alias_id: "01960000-0000-7000-8000-0000000001f1",
        external_id: "7",
        name: "ALFA",
        own_stock: false,
        partner_id: CARRIER_ID,
        partner_name: "Transp. Alfa",
        partner_type: "carrier",
      },
    ],
    product: {
      alias_id: "01960000-0000-7000-8000-0000000001f2",
      external_id: "3",
      name: "SOJA",
      product_category: "grain",
      product_id: "01960000-0000-7000-8000-0000000000d1",
      product_name: "Soja",
      product_subcategory: "soybean",
      product_unit: "kilogram",
    },
    scale_code: "48213",
    scale_id: "01960000-0000-7000-8000-0000000001f3",
    scale_name: "Balança da matriz",
    scale_responsible_name: null,
    scale_responsible_user_id: null,
    second_weighing_at: "2026-10-14T13:00:00Z",
    closed_month: null,
    stock_movement_id: null,
    stock_rejection: null,
    stock_rejection_title_id: null,
    stock_status: "skipped",
    stock_weight_kg: null,
    tare_weight_kg: 15_000,
    third_party: false,
    tractor_plate: null,
    trailer_plates: [],
    origin: "scale",
    manual: null,
    ...overrides,
  };
}

export const SOY_ID = "01960000-0000-7000-8000-0000000000d1";
export const CORN_ID = "01960000-0000-7000-8000-0000000000d3";
export const HARVEST_ID = "01960000-0000-7000-8000-0000000000f1";
export const PRODUCER_ID = "01960000-0000-7000-8000-0000000000b3";
export const BUYER_ID = "01960000-0000-7000-8000-0000000000b4";
export const BOARD_PRICE_ID = "01960000-0000-7000-8000-0000000002b1";
export const CONTRACT_ID = "01960000-0000-7000-8000-0000000002a1";
export const SALE_CONTRACT_ID = "01960000-0000-7000-8000-0000000002a2";
export const FIXATION_ID = "01960000-0000-7000-8000-0000000002c1";
export const LINK_ID = "01960000-0000-7000-8000-0000000002d1";
export const PURCHASE_ID = "01960000-0000-7000-8000-0000000002e1";
export const SALE_ID = "01960000-0000-7000-8000-0000000002f1";
export const WITHDRAWAL_ID = "01960000-0000-7000-8000-0000000003b1";
export const MOVEMENT_ID = "01960000-0000-7000-8000-0000000003a1";

export const SACK = 60_000;

export function sacks(count: number): number {
  return Math.round(count * 100) * (SACK / 100);
}

export function aBoardPrice(overrides: Partial<BoardPriceData> = {}): BoardPriceData {
  return {
    id: BOARD_PRICE_ID,
    product_id: SOY_ID,
    product_name: "Soja",
    price_per_sack: 12_000,
    effective_at: "2026-03-10T11:00:00Z",
    created_at: "2026-03-10T10:58:00Z",
    ...overrides,
  };
}

export function aContract(overrides: Partial<ContractData> = {}): ContractData {
  return {
    id: CONTRACT_ID,
    kind: "purchase",
    partner_id: PRODUCER_ID,
    partner_name: "Produtor A",
    product_id: SOY_ID,
    product_name: "Soja",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    quantity: sacks(500),
    agreed_value: null,
    pricing: "fixed",
    price_per_sack: 6_000,
    premium: null,
    payment_modality: "term",
    payment_term_days: 30,
    payment_due_on: null,
    delivery_from: "2026-03-01",
    delivery_until: "2026-04-30",
    notes: null,
    status: "open",
    closed_at: null,
    shortfall: null,
    created_at: "2026-03-01T12:00:00Z",
    deleted_at: null,
    delivered: 0,
    missing: sacks(500),
    delivered_value: null,
    missing_value: null,
    fixed: 0,
    covered: 0,
    uncovered: sacks(500),
    effective_price: 6_000,
    unpriced_delivered: null,
    average_linked_price: null,
    margin_per_sack: null,
    margin_total: null,
    margin_partial: false,
    number: null,
    brokerage: null,
    commission_per_sack: null,
    margin_after_commission_per_sack: null,
    margin_after_commission_total: null,
    quality_items: [],
    barter: null,
    signed: false,
    attachments: [],
    additional_buyers_count: 0,
    complete: false,
    over_delivered: false,
    ...overrides,
  };
}

export const WITHOUT_QUANTITY = { quantity: null, missing: null, uncovered: null };

export function aSaleContract(overrides: Partial<ContractData> = {}): ContractData {
  return aContract({
    id: SALE_CONTRACT_ID,
    kind: "sale",
    partner_id: BUYER_ID,
    partner_name: "Empresa B",
    quantity: sacks(10_000),
    pricing: "to_be_fixed",
    price_per_sack: null,
    payment_modality: "on_fixation",
    payment_term_days: 10,
    missing: sacks(10_000),
    uncovered: sacks(10_000),
    effective_price: null,
    unpriced_delivered: 0,
    ...overrides,
  });
}

export function aContractByValue(overrides: Partial<ContractData> = {}): ContractData {
  return aContract({
    ...WITHOUT_QUANTITY,
    agreed_value: 10_000_000,
    delivered_value: 3_600_000,
    missing_value: 6_400_000,
    pricing: "to_be_fixed",
    price_per_sack: null,
    premium: 200,
    payment_modality: "on_delivery",
    payment_term_days: null,
    delivered: sacks(450),
    unpriced_delivered: sacks(150),
    effective_price: null,
    ...overrides,
  });
}

export function aFixation(overrides: Partial<FixationData> = {}): FixationData {
  return {
    id: FIXATION_ID,
    contract_id: SALE_CONTRACT_ID,
    fixed_on: "2026-03-10",
    quantity: sacks(1_000),
    price_per_sack: 13_000,
    used_quantity: sacks(600),
    free_quantity: sacks(400),
    receivable_id: TITLE_ID,
    receivable_amount: 7_800_000,
    receivable_status: "open",
    created_at: "2026-03-10T13:00:00Z",
    ...overrides,
  };
}

export function aLinkedContract(overrides: Partial<LinkedContractData> = {}): LinkedContractData {
  return {
    id: CONTRACT_ID,
    partner_id: PRODUCER_ID,
    partner_name: "Produtor A",
    quantity: sacks(500),
    pricing: "fixed",
    price_per_sack: 6_000,
    effective_price: 6_000,
    covered: sacks(500),
    uncovered: 0,
    status: "open",
    number: null,
    ...overrides,
  };
}

export function aContractLink(overrides: Partial<ContractLinkData> = {}): ContractLinkData {
  return {
    id: LINK_ID,
    sale_contract_id: SALE_CONTRACT_ID,
    purchase_contract_id: CONTRACT_ID,
    product_id: SOY_ID,
    product_name: "Soja",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    quantity: sacks(500),
    created_at: "2026-03-11T12:00:00Z",
    purchase_contract: aLinkedContract(),
    sale_contract: aLinkedContract({
      id: SALE_CONTRACT_ID,
      partner_id: BUYER_ID,
      partner_name: "Empresa B",
      quantity: sacks(10_000),
      pricing: "to_be_fixed",
      price_per_sack: null,
      effective_price: 13_000,
      covered: sacks(500),
      uncovered: sacks(9_500),
    }),
    ...overrides,
  };
}

const NO_CONTRACT = {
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

export function aPurchase(overrides: Partial<PurchaseData> = {}): PurchaseData {
  return {
    ...NO_CONTRACT,
    ...NO_TITLE,
    commission: null,
    contract_id: CONTRACT_ID,
    contract_kind: "purchase",
    contract_partner_name: "Produtor A",
    contract_pricing: "fixed",
    contract_price_per_sack: 6_000,
    contract_quantity: sacks(500),
    contract_payment_modality: "term",
    id: PURCHASE_ID,
    producer_id: PRODUCER_ID,
    producer_name: "Produtor A",
    product_id: SOY_ID,
    product_name: "Soja",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    purchased_on: "2026-03-12",
    purchased_at: null,
    quantity: sacks(200),
    status: "priced",
    value: 1_200_000,
    items: [
      {
        quantity: sacks(200),
        price_per_sack: 6_000,
        value: 1_200_000,
        board_price: null,
        board_price_effective_at: null,
        board_price_id: null,
      },
    ],
    spot_price: null,
    rejection_code: null,
    stock_movement_id: null,
    created_at: "2026-03-12T12:00:00Z",
    gross_value: 1_200_000,
    withheld_value: 0,
    net_value: 1_200_000,
    withholdings: [],
    competence: `${(overrides.purchased_on ?? "2026-03-12").slice(0, 7)}-01`,
    competence_pending: null,
    competence_source: "purchased_on",
    competence_pending_reason: null,
    competence_warnings: [],
    withholding_reason: null,
    producer_note: null,
    ...overrides,
  };
}

export function aPurchaseAboveContract(overrides: Partial<PurchaseData> = {}): PurchaseData {
  return aPurchase({
    contract_number: "015",
    contract_price_per_sack: 11_000,
    quantity: sacks(400),
    value: 4_500_000,
    items: [
      {
        quantity: sacks(400),
        price_per_sack: 11_250,
        value: 4_500_000,
        board_price: null,
        board_price_effective_at: null,
        board_price_id: null,
      },
    ],
    gross_value: 4_500_000,
    net_value: 4_500_000,
    over_contract: {
      contract_price_per_sack: 11_000,
      price_per_sack: 12_000,
      quantity: sacks(100),
      value: 1_200_000,
    },
    ...overrides,
  });
}

export function aSale(overrides: Partial<SaleData> = {}): SaleData {
  return {
    ...NO_CONTRACT,
    ...NO_TITLE,
    commission: null,
    contract_id: SALE_CONTRACT_ID,
    contract_kind: "sale",
    contract_partner_name: "Empresa B",
    contract_pricing: "to_be_fixed",
    contract_quantity: sacks(10_000),
    contract_payment_modality: "on_fixation",
    id: SALE_ID,
    buyer_id: BUYER_ID,
    buyer_name: "Empresa B",
    product_id: SOY_ID,
    product_name: "Soja",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    sold_on: "2026-03-12",
    quantity: sacks(600),
    status: "priced",
    price_per_sack: null,
    value: 7_800_000,
    unpriced_quantity: 0,
    items: [
      {
        quantity: sacks(600),
        price_per_sack: 13_000,
        value: 7_800_000,
        board_price: null,
        board_price_effective_at: null,
        board_price_id: null,
        fixation_id: FIXATION_ID,
        fixation_fixed_on: "2026-03-10",
        fixation_receivable_id: TITLE_ID,
        fixation_receivable_amount: 7_800_000,
        fixation_receivable_status: "open",
      },
    ],
    movement_id: "01960000-0000-7000-8000-0000000003a1",
    movement_kind: "exit",
    ticket_id: null,
    ticket_scale_code: null,
    created_at: "2026-03-12T12:00:00Z",
    allocations: [],
    unallocated_quantity: 0,
    version: 1,
    ...overrides,
  };
}

export const SPLIT_CONTRACT_A = "01960000-0000-7000-8000-0000000002a3";
export const SPLIT_CONTRACT_B = "01960000-0000-7000-8000-0000000002a4";

export function aSaleAllocation(overrides: Partial<SaleAllocationData> = {}): SaleAllocationData {
  return {
    ...NO_TITLE,
    id: "01960000-0000-7000-8000-0000000002f7",
    commission: null,
    contract_id: SPLIT_CONTRACT_A,
    contract_number: "037/2026",
    contract_partner_name: "Empresa B",
    contract_price_per_sack: 12_000,
    contract_pricing: "fixed",
    contract_status: "open",
    over_contract: false,
    position: 1,
    quantity: 19_219_800,
    unpriced_quantity: 0,
    value: 3_843_960,
    ...overrides,
  };
}

export function aSplitCandidate(overrides: Partial<SuggestionCandidateData> = {}): SuggestionCandidateData {
  return {
    complete: false,
    contract_id: SPLIT_CONTRACT_A,
    delivered: 0,
    delivery_from: "2026-03-01",
    has_barter: false,
    has_brokerage: false,
    number: "037/2026",
    over_delivered: false,
    partner_name: "Empresa B",
    payment_due_on: null,
    payment_modality: "on_delivery",
    payment_term_days: null,
    premium: null,
    price_per_sack: 12_000,
    pricing: "fixed",
    quantity: sacks(2_000),
    remaining: sacks(2_000),
    status: "open",
    ...overrides,
  };
}

export function aTicketToSplit(overrides: Partial<SaleData> = {}): SaleData {
  return aSale({
    ...NO_CONTRACT,
    ticket_id: TICKET_ID,
    ticket_scale_code: "732",
    sold_on: "2026-03-05",
    quantity: 76_500_000,
    status: "pending",
    value: null,
    unpriced_quantity: 76_500_000,
    unallocated_quantity: 76_500_000,
    items: [],
    version: 3,
    ...overrides,
  });
}

export function aWithdrawal(overrides: Partial<WithdrawalData> = {}): WithdrawalData {
  return {
    ...NO_TITLE,
    fee_exemption: null,
    id: WITHDRAWAL_ID,
    movement_id: MOVEMENT_ID,
    ticket_id: TICKET_ID,
    ticket_scale_code: "48213",
    producer_id: PRODUCER_ID,
    producer_name: "João da Silva",
    product_id: CORN_ID,
    product_name: "Milho",
    harvest_id: HARVEST_ID,
    harvest_name: "Milho 2025",
    quantity: sacks(300),
    withdrawn_on: "2026-10-14",
    status: "priced",
    charge: { fee_per_sack: 300, value: 90_000 },
    created_at: "2026-10-14T13:00:00Z",
    title_id: TITLE_ID,
    title_description: "Taxa de secagem e limpeza de Milho em 14/10/2026",
    title_amount: 90_000,
    title_status: "open",
    title_overdue: false,
    title_next_due_on: "2026-10-14",
    title_installments_count: 1,
    partner_contract: null,
    partner_contract_linkable: null,
    waived_by_service_contract: null,
    waived_quantity: 0,
    charged_quantity: overrides.quantity ?? sacks(300),
    uncovered_quantity: 0,
    waiver_allocations: [],
    title_has_settlements: false,
    ...overrides,
  };
}

type CompanyWithdrawalData = components["schemas"]["CompanyWithdrawalData"];

export const COMPANY_WITHDRAWAL_ID = "01960000-0000-7000-8000-0000000003c1";

export function aCompanyWithdrawal(overrides: Partial<CompanyWithdrawalData> = {}): CompanyWithdrawalData {
  return {
    id: COMPANY_WITHDRAWAL_ID,
    movement_id: MOVEMENT_ID,
    ticket_id: TICKET_ID,
    ticket_scale_code: "48213",
    product_id: CORN_ID,
    product_name: "Milho",
    harvest_id: HARVEST_ID,
    harvest_name: "Milho 2026",
    quantity: sacks(40),
    withdrawn_on: "2026-10-05",
    status: "answered",
    purpose: "donation",
    reason: "Festa da comunidade",
    recipient_id: PRODUCER_ID,
    recipient_name: "Maria",
    answered_by_name: "Ana",
    answered_at: "2026-10-06T13:00:00Z",
    can_become_sale: false,
    cost: 472_000,
    version: 3,
    ...overrides,
  };
}

type PlantingData = components["schemas"]["PlantingData"];

export const PLANTING_ID = "01960000-0000-7000-8000-0000000007a1";
export const PLANTING_HARVEST_ID = "01960000-0000-7000-8000-0000000000f1";

export function aPlanting(overrides: Partial<PlantingData> = {}): PlantingData {
  return {
    id: PLANTING_ID,
    field_id: "01960000-0000-7000-8000-0000000007b1",
    field_name: "Talhão A",
    property_name: "Fazenda Boa Vista",
    harvest_id: PLANTING_HARVEST_ID,
    harvest_name: "Soja 2025/26",
    crop: "soybean",
    cultivar: null,
    season: null,
    planted_area_m2: 242_000,
    planted_on: null,
    starts_on: null,
    ends_on: null,
    created_at: "2026-10-10T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function accountTotals(rows: AccountData[]) {
  const sum = (accounts: AccountData[]) => accounts.reduce((value, account) => value + account.balance, 0);
  return {
    balance: sum(rows.filter((row) => !row.has_bills)),
    cards_owed: Math.abs(sum(rows.filter((row) => row.has_bills && row.balance < 0))),
  };
}

export function accountPageOf(rows: AccountData[]) {
  const page = pageOf(rows);
  return { ...page, meta: { ...page.meta, totals: accountTotals(rows) } };
}
