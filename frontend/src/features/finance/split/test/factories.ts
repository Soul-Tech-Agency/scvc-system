import { aPurchase, aSale, aSaleContract, BUYER_ID, HARVEST_ID, PRODUCER_ID, SOY_ID, TICKET_ID } from "../../test/factories";
import type {
  NoteCoverData,
  PurchaseSplitView,
  SaleAllocation,
  SplitCandidate,
  SplitPurchase,
  SplitSale,
  TicketPurchase,
} from "../api/types";

export const sc = (count: number): number => Math.round(count * 100) * 600;

export const CONTRACT_A = "01960000-0000-7000-8000-00000000a001";
export const CONTRACT_B = "01960000-0000-7000-8000-00000000a002";
export const CONTRACT_C = "01960000-0000-7000-8000-00000000a003";
export const INVOICE_ID = "01960000-0000-7000-8000-00000000a0f1";

export function aCandidate(overrides: Partial<SplitCandidate> = {}): SplitCandidate {
  return {
    contract_id: CONTRACT_A,
    number: "001/2026",
    partner_name: "Agro Comercial Ltda",
    delivery_from: "2026-02-01",
    quantity: sc(1000),
    delivered: 0,
    remaining: sc(1000),
    complete: false,
    over_delivered: false,
    pricing: "fixed",
    price_per_sack: 12_000,
    premium: null,
    status: "open",
    payment_modality: "on_delivery",
    payment_term_days: null,
    payment_due_on: null,
    has_brokerage: false,
    has_barter: false,
    ...overrides,
  };
}

export function aNote(overrides: Partial<NoteCoverData> = {}): NoteCoverData {
  return { invoice_id: INVOICE_ID, number: "1201", basis: "sacas", status: "authorized", ...overrides };
}

export function anAllocation(overrides: Partial<SaleAllocation> = {}): SaleAllocation {
  return {
    id: "01960000-0000-7000-8000-00000000a101",
    position: 1,
    contract_id: CONTRACT_A,
    contract_number: "001/2026",
    contract_partner_name: "Agro Comercial Ltda",
    contract_pricing: "fixed",
    contract_price_per_sack: 12_000,
    contract_status: "open",
    quantity: sc(100),
    value: 1_200_000,
    unpriced_quantity: 0,
    over_contract: false,
    title_id: null,
    title_status: null,
    title_next_due_on: null,
    title_overdue: null,
    commission: null,
    note: null,
    locked: null,
    ...overrides,
  };
}

export function aSplitSale(overrides: Partial<SplitSale> = {}): SplitSale {
  const base = aSale({
    contract_id: null,
    contract_kind: null,
    contract_partner_name: null,
    contract_pricing: null,
    contract_quantity: null,
    contract_payment_modality: null,
    buyer_id: BUYER_ID,
    buyer_name: "Agro Comercial Ltda",
    quantity: sc(400),
    status: "pending",
    value: null,
    items: [],
    unpriced_quantity: sc(400),
    ticket_id: TICKET_ID,
    ticket_scale_code: "901",
    sold_on: "2026-03-05",
  });
  return {
    ...base,
    version: 3,
    allocations: [],
    unallocated_quantity: sc(400),
    remainder_note: null,
    ...overrides,
  };
}

export function aSplitPurchase(overrides: Partial<SplitPurchase> = {}): SplitPurchase {
  return {
    ...aPurchase(),
    ticket_id: null,
    ticket_scale_code: null,
    ticket_alert: null,
    awaiting_fixation: false,
    fixed_on: null,
    note: null,
    ...overrides,
  };
}

export function aTicketPurchase(overrides: Partial<TicketPurchase> = {}): TicketPurchase {
  return {
    id: "01960000-0000-7000-8000-00000000a201",
    contract_id: CONTRACT_A,
    contract_number: "003/2026",
    contract_partner_name: "Ana",
    quantity: sc(100),
    price_per_sack: 11_800,
    awaiting_fixation: false,
    status: "priced",
    note: null,
    ticket_alert: null,
    ...overrides,
  };
}

export function aPurchaseSplitView(overrides: Partial<PurchaseSplitView> = {}): PurchaseSplitView {
  return {
    ticket: {
      id: TICKET_ID,
      scale_code: "48213",
      final_weight: sc(400),
      producer_id: PRODUCER_ID,
      producer_name: "Ana",
      product_id: SOY_ID,
      product_name: "Soja",
      harvest_id: HARVEST_ID,
      harvest_name: "Soja 2025/26",
      second_weighing_at: "2026-03-10T14:00:00-03:00",
      ticket_alert: null,
    },
    purchases: [],
    purchased_quantity: 0,
    in_deposit_quantity: sc(400),
    candidates: [],
    suggestion: { lines: [] },
    ...overrides,
  };
}

export function aFlaggedSaleContract(flags: { complete?: boolean; over_delivered?: boolean } = {}) {
  return { ...aSaleContract(), complete: false, over_delivered: false, ...flags };
}
