import type {
  Linkable,
  LinkableContract,
  PartnerContract,
  PartnerContractAttachment,
  PartnerContractListItem,
  PartnerContractLoad,
} from "../api/types";

export const SELLER_ID = "01960000-0000-7000-8000-0000000000c1";
export const BUYER_ID = "01960000-0000-7000-8000-0000000000c2";
export const PRODUCT_ID = "01960000-0000-7000-8000-0000000000c3";
export const HARVEST_ID = "01960000-0000-7000-8000-0000000000c4";
export const PARTNER_CONTRACT_ID = "01960000-0000-7000-8000-0000000000c5";
export const WITHDRAWAL_ID = "01960000-0000-7000-8000-0000000000c6";

/** 1 saca = 60 000 g. */
export const SACK = 60_000;

export function aPartnerContract(overrides: Partial<PartnerContract> = {}): PartnerContract {
  return {
    id: PARTNER_CONTRACT_ID,
    label: "Contrato de sócio",
    number: "004/2026",
    status: "open",
    seller_id: SELLER_ID,
    seller_name: "Marco",
    seller_is_shareholder: true,
    buyer_id: BUYER_ID,
    buyer_name: "Trading Y",
    product_id: PRODUCT_ID,
    product_name: "Soja",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    quantity: 5000 * SACK,
    price_per_sack: 12_100,
    delivery_from: "2026-11-10",
    delivery_until: "2026-11-30",
    notes: null,
    delivered: 1200 * SACK,
    to_deliver: 3800 * SACK,
    over_delivered: 0,
    loads: [],
    attachments: [],
    closed_at: null,
    closed_by: null,
    created_at: "2026-11-05T12:00:00-03:00",
    version: 1,
    ...overrides,
  };
}

export function aPartnerContractItem(overrides: Partial<PartnerContractListItem> = {}): PartnerContractListItem {
  const item: Partial<PartnerContract> = { ...aPartnerContract(overrides) };
  delete item.loads;
  delete item.attachments;
  return item as PartnerContractListItem;
}

export function aLoad(overrides: Partial<PartnerContractLoad> = {}): PartnerContractLoad {
  return {
    withdrawal_id: WITHDRAWAL_ID,
    withdrawn_on: "2026-11-12",
    ticket_id: "01960000-0000-7000-8000-0000000000d1",
    ticket_scale_code: "48213",
    quantity: 600 * SACK,
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    harvest_differs: false,
    fee_status: "open",
    ...overrides,
  };
}

export function anAttachment(overrides: Partial<PartnerContractAttachment> = {}): PartnerContractAttachment {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    kind: "document",
    content_type: "application/pdf",
    size_bytes: 215_040,
    file_name: "contrato-socio-004-2026-1.pdf",
    withdrawal_id: null,
    withdrawal_ticket_scale_code: null,
    withdrawal_linked: null,
    uploaded_by: { id: "01960000-0000-7000-8000-0000000000a1", name: "Ana" },
    uploaded_at: "2026-11-12T10:00:00-03:00",
    removed_by: null,
    removed_at: null,
    ...overrides,
  };
}

export function aLinkableContract(overrides: Partial<LinkableContract> = {}): LinkableContract {
  return {
    id: PARTNER_CONTRACT_ID,
    number: "004/2026",
    label: "Contrato de sócio",
    seller_name: "Marco",
    buyer_name: "Trading Y",
    product_name: "Soja",
    harvest_name: "Soja 2025/26",
    to_deliver: 3800 * SACK,
    ...overrides,
  };
}

export function aLinkable(overrides: Partial<Linkable> = {}): Linkable {
  return {
    withdrawal: {
      id: WITHDRAWAL_ID,
      ticket_id: "01960000-0000-7000-8000-0000000000d1",
      ticket_scale_code: "48240",
      withdrawn_on: "2026-11-14",
      quantity: 600 * SACK,
      harvest_id: HARVEST_ID,
      harvest_name: "Soja 2025/26",
      partner_contract: null,
      product_name: "Soja",
      seller_name: "Marco",
      version: 1,
    },
    contracts: [aLinkableContract()],
    ...overrides,
  };
}
