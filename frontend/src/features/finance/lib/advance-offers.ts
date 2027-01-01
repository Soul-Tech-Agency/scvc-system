import type { Fixation } from "../api/fixations";
import type { Purchase } from "../api/purchases";
import type { Sale } from "../api/sales";

type Load = Purchase | Sale;

export type LoadBill = Pick<Load, "title_id" | "title_advance_available" | "title_open_amount">;

export type AdvanceOffer = { bills: readonly string[]; waiting: boolean; byButton?: boolean };

export const NO_OFFER: AdvanceOffer = { bills: [], waiting: false };

export function hasAdvanceToDeduct({ title_id, title_advance_available, title_open_amount }: LoadBill): boolean {
  return title_id !== null && title_open_amount !== 0 && (title_advance_available ?? 0) > 0;
}

export function fixationToDeduct({
  receivable_id,
  receivable_advance_available,
  receivable_open_amount,
}: Fixation): string | null {
  return receivable_open_amount !== 0 && (receivable_advance_available ?? 0) > 0 ? receivable_id : null;
}

export function offerOf(load: Load): AdvanceOffer {
  const rows: LoadBill[] = "allocations" in load ? [load, ...load.allocations] : [load];
  const bills = rows.flatMap((row) => (row.title_id !== null && hasAdvanceToDeduct(row) ? [row.title_id] : []));
  return {
    bills: [...new Set(bills)],
    waiting: "producer_id" in load && load.status === "priced" && load.title_id === null,
  };
}

let arrival: { id: string; offer: AdvanceOffer } | null = null;

export function offerOnArrival(load: Load): void {
  arrival = { id: load.id, offer: offerOf(load) };
}

export function arrivalOffer(id: string): AdvanceOffer {
  return arrival?.id === id ? arrival.offer : NO_OFFER;
}

export function forgetArrivalOffer(): void {
  arrival = null;
}
