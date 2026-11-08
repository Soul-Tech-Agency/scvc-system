// Hand-written mirror of the ADR 0019 API sketch (docs/adr/0019-partner-contracts.md).
// Replace with the generated `components["schemas"]` once the backend's openapi.json has these routes.
// Quantities are grams, money is cents.

export type PartnerContractStatus = "open" | "closed";

export type PartnerContractLoad = {
  withdrawal_id: string;
  withdrawn_on: string;
  ticket_id: string | null;
  ticket_scale_code: string | null;
  quantity: number;
  harvest_id: string | null;
  harvest_name: string | null;
  harvest_differs: boolean;
  fee_status: string;
};

export type PartnerContractAttachment = {
  id: string;
  kind: string;
  content_type: string;
  size_bytes: number;
  file_name: string;
  withdrawal_id: string | null;
  withdrawal_ticket_scale_code: string | null;
  withdrawal_linked: boolean | null;
  uploaded_by: { user_id: string; name: string | null };
  uploaded_at: string;
  removed_by: { user_id: string; name: string | null } | null;
  removed_at: string | null;
};

export type PartnerContract = {
  id: string;
  label: string;
  number: string;
  status: PartnerContractStatus;
  seller_id: string;
  seller_name: string | null;
  seller_is_shareholder: boolean;
  buyer_id: string;
  buyer_name: string | null;
  product_id: string;
  product_name: string;
  harvest_id: string;
  harvest_name: string;
  quantity: number;
  price_per_sack: number;
  delivery_from: string;
  delivery_until: string;
  notes: string | null;
  delivered: number;
  to_deliver: number;
  over_delivered: number;
  loads?: PartnerContractLoad[];
  attachments?: PartnerContractAttachment[];
  closed_at: string | null;
  closed_by: string | null;
  created_at: string;
  version: number;
};

export type PartnerContractListItem = Omit<PartnerContract, "loads" | "attachments">;

export type ListMeta = { page: number; per_page: number; total: number };
export type PartnerContractList = { data: PartnerContractListItem[]; meta: ListMeta };

export type PartnerContractListParams = {
  status?: PartnerContractStatus;
  seller_id?: string;
  buyer_id?: string;
  product_id?: string;
  harvest_id?: string;
  number?: string;
  page?: number;
  per_page?: number;
};

export type RegisterPartnerContractBody = {
  number?: string;
  seller_id: string;
  buyer_id: string;
  product_id: string;
  harvest_id: string;
  quantity: number;
  price_per_sack: number;
  delivery_from: string;
  delivery_until: string;
  notes?: string | null;
};

export type UpdatePartnerContractBody = {
  version: number;
  number?: string;
  buyer_id?: string;
  quantity?: number;
  price_per_sack?: number;
  delivery_from?: string;
  delivery_until?: string;
  notes?: string | null;
};

export type SellerOption = { partner_id: string; name: string | null; is_shareholder: boolean };
export type EligibleSeller = { partner_id: string; name: string | null };

export type SellerBalance = { balance: number; open_to_deliver: number; available: number };
export type SellerBalanceParams = {
  seller_id: string;
  product_id: string;
  harvest_id: string;
  exclude_id?: string;
};

export type LinkableWithdrawal = {
  id: string;
  ticket_id: string | null;
  ticket_scale_code: string | null;
  withdrawn_on: string;
  quantity: number;
  harvest_id: string | null;
  harvest_name: string | null;
  partner_contract: { id: string; number: string; label: string } | null;
  /** Not in the API's linkable withdrawal (OpenAPI 8f5d8270); callers pass the name through the dialog's prefill. */
  product_name?: string | null;
};

export type LinkableContract = {
  id: string;
  number: string;
  label: string;
  seller_name: string | null;
  buyer_name: string | null;
  product_name: string | null;
  harvest_name: string | null;
  to_deliver: number;
};

export type Linkable = {
  withdrawal: LinkableWithdrawal;
  contracts: LinkableContract[];
  reversed?: boolean;
};

export type HarvestPositionPartnerContract = {
  id: string;
  number: string;
  /** The position line carries no label (OpenAPI 8f5d8270): the screen falls back to the fixed one. */
  label?: string;
  status: PartnerContractStatus;
  seller_id: string;
  seller_name: string | null;
  buyer_id: string;
  buyer_name: string | null;
  quantity: number;
  delivered: number;
  to_deliver: number;
  price_per_sack: number;
};

export type HarvestPositionPartnerProduct = {
  product_id: string;
  product_name: string | null;
  contracts: HarvestPositionPartnerContract[];
  totals: { quantity: number; delivered: number; to_deliver: number };
};
