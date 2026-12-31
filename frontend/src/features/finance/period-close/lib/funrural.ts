import type { components } from "@/lib/api/schema";

export type RecomputePlan = components["schemas"]["RecomputeCompetenceData"];
type PlanItem = RecomputePlan["items"][number];
type PlanMonth = RecomputePlan["months"][number];

export type KeptReason = "paid" | "other_paid" | "month_closed" | "installments";

export type FunruralGuide = {
  key: string;
  tax: string;
  month: string;
  before: number;
  after: number;
};

export type KeptGuide = FunruralGuide & { settled: number; reason: KeptReason };

export type FunruralPreview = {
  purchaseIds: string[];
  planDigest: string | null;
  changed: FunruralGuide[];
  kept: KeptGuide[];
};

const APPLIED = new Set(["move", "pending_cleared", "competence_only"]);
const KEPT_REASONS: Record<string, KeptReason> = {
  held_leaving_settled: "other_paid",
  held_entering_settled: "other_paid",
  emptying_settled_month: "other_paid",
  held_period_closed: "month_closed",
  held_installments: "installments",
};

function guideOf(month: PlanMonth, after: number): FunruralGuide {
  return {
    key: `${month.tax_id}|${month.month}`,
    tax: month.tax_name ?? "Imposto",
    month: month.month.slice(0, 7),
    before: month.payable_before,
    after,
  };
}

function keptReason(month: PlanMonth, items: PlanItem[]): KeptReason {
  if (month.settled > 0) return "paid";
  const reasons = items
    .filter(
      (item) =>
        (item.competence === month.month || item.resolved === month.month) &&
        item.amounts.some(({ tax_id }) => tax_id === month.tax_id),
    )
    .map((item) => KEPT_REASONS[item.outcome]);
  return reasons.find((reason) => reason !== undefined) ?? "other_paid";
}

type Simulate = (purchaseIds?: string[]) => Promise<RecomputePlan>;

export type RecomputeTarget = { month: string } | { purchaseId: string };

async function purchasesOfMonth(month: string, simulate: Simulate): Promise<string[]> {
  const competence = `${month}-01`;
  const company = await simulate();
  return company.items
    .filter((item) => item.competence === competence || item.resolved === competence)
    .map((item) => item.purchase_id);
}

export async function previewFunrural(target: RecomputeTarget, simulate: Simulate): Promise<FunruralPreview> {
  const purchaseIds = "month" in target ? await purchasesOfMonth(target.month, simulate) : [target.purchaseId];
  if (purchaseIds.length === 0) return { purchaseIds, planDigest: null, changed: [], kept: [] };

  const plan = await simulate(purchaseIds);
  return {
    purchaseIds,
    planDigest: plan.items.some((item) => APPLIED.has(item.outcome)) ? plan.plan_digest : null,
    changed: plan.months
      .filter((row) => row.payable_before !== row.payable_after)
      .map((row) => guideOf(row, row.payable_after)),
    kept: plan.months
      .filter((row) => row.held_difference !== 0)
      .map((row) => ({
        ...guideOf(row, row.payable_before + row.held_difference),
        settled: row.settled,
        reason: keptReason(row, plan.items),
      })),
  };
}
