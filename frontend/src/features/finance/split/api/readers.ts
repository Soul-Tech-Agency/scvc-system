import type {
  ContractFlags,
  NoteCoverData,
  PurchaseSplitFields,
  SaleAllocation,
  SaleSplitFields,
  SplitPurchase,
  SplitSale,
  TicketAlert,
} from "./types";

type Loose = Record<string, unknown>;

function loose(record: object): Loose {
  return record as Loose;
}

function numberOr(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function stringOrNull(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function noteOf(value: unknown): NoteCoverData | null {
  if (typeof value !== "object" || value === null) return null;
  const note = loose(value);
  if (typeof note.invoice_id !== "string") return null;
  const basis = note.basis === "sacas" ? "sacas" : "ticket";
  const status = note.status === "processing" ? "processing" : "authorized";
  const number = typeof note.number === "number" ? String(note.number) : stringOrNull(note.number);
  return { invoice_id: note.invoice_id, number, basis, status };
}

function alertOf(value: unknown): TicketAlert | null {
  return value === "ticket_reverted" || value === "purchases_exceed_ticket" ? value : null;
}

function allocationsOf(value: unknown): SaleAllocation[] {
  if (!Array.isArray(value)) return [];
  return value
    .filter((item): item is Loose => typeof item === "object" && item !== null)
    .map((item) => ({ ...(item as SaleAllocation), note: noteOf(item.note) }))
    .sort((a, b) => numberOr(a.position, 0) - numberOr(b.position, 0));
}

export function saleSplitFieldsOf<T extends object & { quantity: number }>(sale: T): SaleSplitFields {
  const record = loose(sale);
  const allocations = allocationsOf(record.allocations);
  const allocated = allocations.reduce((sum, allocation) => sum + allocation.quantity, 0);
  return {
    version: numberOr(record.version, 0),
    allocations,
    unallocated_quantity: numberOr(record.unallocated_quantity, Math.max(sale.quantity - allocated, 0)),
    remainder_note: noteOf(record.remainder_note),
  };
}

export function splitSaleOf<T extends object & { quantity: number }>(sale: T): T & SaleSplitFields {
  return { ...sale, ...saleSplitFieldsOf(sale) };
}

export function purchaseSplitFieldsOf(purchase: object): PurchaseSplitFields {
  const record = loose(purchase);
  return {
    ticket_id: stringOrNull(record.ticket_id),
    ticket_scale_code: stringOrNull(record.ticket_scale_code),
    ticket_alert: alertOf(record.ticket_alert),
    ticket_excess: typeof record.ticket_excess === "number" ? record.ticket_excess : null,
    awaiting_fixation: record.awaiting_fixation === true,
    fixed_on: stringOrNull(record.fixed_on),
    negotiated_difference: typeof record.negotiated_difference === "number" ? record.negotiated_difference : null,
    fixation_board_price: typeof record.fixation_board_price === "number" ? record.fixation_board_price : null,
    fixation_premium: typeof record.fixation_premium === "number" ? record.fixation_premium : null,
    price_note: stringOrNull(record.price_note),
    note: noteOf(record.note),
  };
}

export function splitPurchaseOf<T extends object>(purchase: T): T & PurchaseSplitFields {
  return { ...purchase, ...purchaseSplitFieldsOf(purchase) };
}

export function contractFlagsOf(contract: object): ContractFlags {
  const record = loose(contract);
  return { complete: record.complete === true, over_delivered: record.over_delivered === true };
}

export type { SplitPurchase, SplitSale };
