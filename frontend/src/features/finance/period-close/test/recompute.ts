import type { PlanGuide, RecomputePlan } from "../lib/funrural";

type Item = RecomputePlan["items"][number];
type Month = RecomputePlan["months"][number];

const TAX = "0a100000-0000-4000-8000-000000000001";

export function anItem(purchaseId: string, competence: string, resolved: string, amount: number, outcome = "move"): Item {
  return {
    purchase_id: purchaseId,
    purchased_on: "2026-07-10",
    producer_id: "0a300000-0000-4000-8000-000000000001",
    producer_name: "João da Silva",
    competence,
    resolved,
    source: "document",
    warnings: [],
    amounts: [{ tax_id: TAX, tax_name: "Funrural", amount }],
    outcome,
  };
}

export function aGuide(month: string, before: number, after: number, settled = 0, heldDifference = 0): Month {
  return {
    tax_id: TAX,
    tax_name: "Funrural",
    month,
    withheld_before: before,
    withheld_after: after,
    payable_id: null,
    payable_before: before,
    payable_after: after,
    settled,
    overpaid_after: 0,
    held_difference: heldDifference,
  };
}

export function figures(original: number, reversed = 0, paid = 0): PlanGuide["before"] {
  return { original, reversed, paid, open: original - reversed - paid };
}

export function aPlanGuide(
  month: string,
  before: PlanGuide["before"],
  after: PlanGuide["after"] = before,
  values: Partial<PlanGuide> = {},
): PlanGuide {
  return {
    tax_id: TAX,
    tax_name: "Funrural",
    month,
    number: 1,
    title_id: `0a400000-0000-4000-8000-0000000000${month.slice(5, 7)}`,
    description: `Funrural retido em ${month.slice(5, 7)}/${month.slice(0, 4)}`,
    before,
    after,
    held: 0,
    notice: null,
    ...values,
  };
}

export function aPlan(digest: string, items: Item[], months: Month[]): RecomputePlan {
  return {
    mode: "dry_run",
    plan_digest: digest,
    items,
    months,
    ignored_notes: [],
    link_suggestions: [],
    summary: {
      moves: items.length,
      forced: 0,
      held: 0,
      emptying: 0,
      held_installments: 0,
      competence_only: 0,
      issue_date_unknown: 0,
      pending_cleared: 0,
    },
  };
}
