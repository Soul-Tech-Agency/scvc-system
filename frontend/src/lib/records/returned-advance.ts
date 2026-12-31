import type { components } from "@/lib/api/schema";

type Bill = Pick<components["schemas"]["TitleSummaryData"], "title_id" | "title_advance_amount" | "title_settled_amount">;

export function returnedAdvance(operation: Bill & { allocations?: readonly Bill[] }): number {
  const bills = new Map([operation, ...(operation.allocations ?? [])].map((bill) => [bill.title_id, bill]));
  let deducted = 0;
  let settled = 0;
  for (const bill of bills.values()) {
    deducted += bill.title_advance_amount ?? 0;
    settled += bill.title_settled_amount ?? 0;
  }
  return settled === deducted ? deducted : 0;
}
