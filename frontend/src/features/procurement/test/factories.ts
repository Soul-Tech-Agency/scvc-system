import type { components } from "@/lib/api/schema";

type PurchaseRequestData = components["schemas"]["PurchaseRequestData"];
type ListItemData = components["schemas"]["PurchaseRequestListItemData"];
type QuoteData = components["schemas"]["QuoteData"];
type ChoiceData = components["schemas"]["ChoiceData"];
type ApprovalData = components["schemas"]["ApprovalData"];

export const ME_ID = "01960000-0000-7000-8000-0000000000c1";
export const ANA_ID = "01960000-0000-7000-8000-0000000000c2";

export function aQuote(overrides: Partial<QuoteData> = {}): QuoteData {
  return {
    id: "quote-a",
    store_name: "Casa do Construtor",
    product_unit_price: 3800,
    service_unit_price: 500,
    link: null,
    model: null,
    quantity: null,
    freight: 0,
    notes: null,
    total: 43000,
    lowest: false,
    ...overrides,
  };
}

export const THREE_QUOTES: QuoteData[] = [
  aQuote(),
  aQuote({ id: "quote-b", store_name: "Loja B", product_unit_price: 4100, service_unit_price: 0, total: 41000, lowest: true }),
  aQuote({ id: "quote-c", store_name: "Loja C", product_unit_price: 3650, service_unit_price: 800, total: 44500 }),
];

export function aChoice(overrides: Partial<ChoiceData> = {}): ChoiceData {
  return {
    quote_id: "quote-c",
    store_name: "Loja C",
    amount: 44500,
    lowest: false,
    reason: "Entrega no mesmo dia",
    chosen_by: ANA_ID,
    chosen_by_name: "Ana",
    chosen_at: "2026-10-14T15:30:00-03:00",
    ...overrides,
  };
}

export function anApproval(overrides: Partial<ApprovalData> = {}): ApprovalData {
  return {
    decision: "approved",
    quote_id: "quote-c",
    store_name: "Loja C",
    amount: 44500,
    note: null,
    decided_by: ME_ID,
    decided_by_name: "Marco",
    decided_at: "2026-10-14T16:00:00-03:00",
    ...overrides,
  };
}

export function aRequest(overrides: Partial<PurchaseRequestData> = {}): PurchaseRequestData {
  return {
    id: "request-12",
    number: "012/2026",
    requested_on: "2026-10-14",
    item: "Cimento CP-II 50 kg",
    product_id: null,
    product_name: null,
    quantity: "10",
    unit: "bag",
    requested_by: "Zé (oficina)",
    notes: null,
    status: "waiting",
    pending_expense: false,
    quotes: [],
    lowest_total: null,
    task: null,
    mark: null,
    choice: null,
    approval: null,
    bought: null,
    cancellation: null,
    expense: null,
    version: 3,
    created_at: "2026-10-14T10:00:00-03:00",
    ...overrides,
  };
}

export function quoting(overrides: Partial<PurchaseRequestData> = {}): PurchaseRequestData {
  return aRequest({ status: "quoting", quotes: THREE_QUOTES, lowest_total: 41000, ...overrides });
}

export function aListItem(overrides: Partial<ListItemData> = {}): ListItemData {
  const request: Partial<PurchaseRequestData> = aRequest();
  delete request.quotes;
  return { ...(request as Omit<PurchaseRequestData, "quotes">), quotes_count: 0, ...overrides };
}
