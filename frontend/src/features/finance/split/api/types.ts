import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type NoteBasis = "ticket" | "sacas";
export type NoteStatus = "processing" | "authorized";

export type NoteCoverData = {
  invoice_id: string;
  number: string | null;
  basis: NoteBasis;
  status: NoteStatus;
};

export type AllocationLock = {
  reason: "settlement" | "note";
  title_id?: string | null;
  invoice_id?: string | null;
};

export type SaleAllocation = {
  id: string;
  position: number;
  contract_id: string;
  contract_number: string | null;
  contract_partner_name: string | null;
  contract_pricing: string;
  contract_price_per_sack: number | null;
  contract_status: string;
  quantity: number;
  value: number | null;
  unpriced_quantity: number;
  over_contract: boolean;
  title_id: string | null;
  title_status: string | null;
  title_next_due_on: string | null;
  title_overdue: boolean | null;
  commission: Schemas["DeliveryCommissionData"] | null;
  note: NoteCoverData | null;
  locked: AllocationLock | null;
};

export type SaleSplitFields = {
  version: number;
  allocations: SaleAllocation[];
  unallocated_quantity: number;
  remainder_note: NoteCoverData | null;
};

export type SplitSale = Schemas["SaleData"] & SaleSplitFields;

export type SplitCandidate = {
  contract_id: string;
  number: string | null;
  partner_name: string | null;
  delivery_from: string | null;
  quantity: number;
  delivered: number;
  remaining: number;
  complete: boolean;
  over_delivered: boolean;
  pricing: string;
  price_per_sack: number | null;
  premium: number | null;
  status?: string;
  payment_modality?: string | null;
  payment_term_days?: number | null;
  payment_due_on?: string | null;
  has_brokerage?: boolean;
  has_barter?: boolean;
};

export type SplitSuggestionLine = { contract_id: string; quantity: number };

export type AllocationSuggestion = {
  candidates: SplitCandidate[];
  lines: SplitSuggestionLine[];
};

export type SetAllocationsBody = {
  version: number;
  allocations: SplitSuggestionLine[];
  remainder_price_per_sack?: number | null;
  confirm_over_contract?: boolean;
  correction?: { note: string };
};

export type TicketAlert = "ticket_reverted" | "purchases_exceed_ticket";

export type PurchaseSplitFields = {
  ticket_id: string | null;
  ticket_scale_code: string | null;
  ticket_alert: TicketAlert | null;
  ticket_excess?: number | null;
  awaiting_fixation: boolean;
  fixed_on: string | null;
  negotiated_difference?: number | null;
  fixation_board_price?: number | null;
  fixation_premium?: number | null;
  price_note?: string | null;
  note: NoteCoverData | null;
};

export type SplitPurchase = Schemas["PurchaseData"] & PurchaseSplitFields;

export type ContractFlags = { complete: boolean; over_delivered: boolean };

export type SplitTicket = {
  id: string;
  scale_code: string;
  final_weight: number;
  producer_id: string;
  producer_name: string | null;
  product_id: string;
  product_name: string | null;
  harvest_id: string | null;
  harvest_name: string | null;
  second_weighing_at: string;
  ticket_alert: TicketAlert | null;
};

export type TicketPurchase = {
  id: string;
  contract_id: string | null;
  contract_number: string | null;
  contract_partner_name: string | null;
  quantity: number;
  price_per_sack: number | null;
  awaiting_fixation: boolean;
  status: string;
  note: NoteCoverData | null;
  ticket_alert: TicketAlert | null;
};

export type PurchaseSplitView = {
  ticket: SplitTicket;
  purchases: TicketPurchase[];
  purchased_quantity: number;
  in_deposit_quantity: number;
  active_purchase_count?: number;
  candidates: SplitCandidate[];
  suggestion: { lines: SplitSuggestionLine[] };
};

export type PurchaseSplitLineBody =
  | { contract_id: string; quantity: number; withholding_tax_ids?: string[] | null }
  | {
      spot_price: { board_price_id: string | null; premium: number };
      quantity: number;
      withholding_tax_ids?: string[] | null;
    };

export type PurchaseSplitBody = {
  ticket_id: string;
  purchased_on: string;
  expected_in_deposit: number;
  confirm_over_contract?: boolean;
  confirm_negative_balance?: boolean;
  lines: PurchaseSplitLineBody[];
};

export type PurchaseTicketOption = {
  ticket_id: string;
  scale_code: string;
  second_weighing_at: string;
  final_weight: number;
  purchased_quantity: number;
  free_quantity: number;
  harvest_id: string | null;
};

export type PurchaseTicketParams = {
  producer_id: string;
  product_id: string;
  harvest_id?: string;
  q?: string;
};

export type FixPurchaseBody = {
  fixed_on: string;
  board_price_id?: string | null;
  price_per_sack?: number | null;
  price_note?: string | null;
  withholding_tax_ids?: string[] | null;
  installments?: { due_on: string; amount: number }[] | null;
};

export type LinkPurchaseBody = { ticket_id: string | null };
