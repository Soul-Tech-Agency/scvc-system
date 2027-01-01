import type { components } from "@/lib/api/schema";

export type RecomputePlan = components["schemas"]["RecomputeCompetenceData"];
type PlanItem = RecomputePlan["items"][number];
type PlanMonth = RecomputePlan["months"][number];
export type PlanGuide = components["schemas"]["RecomputeGuideData"];

export type KeptReason = "paid" | "other_paid" | "month_closed" | "installments";

export type FunruralGuide = {
  key: string;
  tax: string;
  month: string;
  before: number;
  after: number;
};

export type KeptGuide = FunruralGuide & {
  settled: number;
  reason: KeptReason;
  notice: string | null;
  together: boolean;
};

export type FunruralPreview = {
  purchaseIds: string[];
  planDigest: string | null;
  changed: FunruralGuide[];
  kept: KeptGuide[];
  canForce: boolean;
};

export type ForcedPreview = {
  purchaseIds: string[];
  planDigest: string | null;
  note: string;
  changed: PlanGuide[];
  kept: (PlanGuide & { together: boolean })[];
  periodClosed: boolean;
  onlyUndone: boolean;
};

const APPLIED = new Set(["move", "forced_move", "pending_cleared", "competence_only"]);
const STAYS_ON_GUIDE = new Set(["held_leaving_settled", "emptying_settled_month", "held_installments"]);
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

function isSameMonth(guide: PlanGuide, other: { tax_id: string; month: string }): boolean {
  return guide.tax_id === other.tax_id && guide.month === other.month;
}

function canForce({ guides, items }: RecomputePlan): boolean {
  if (!guides) return false;
  return (
    items.some((item) => item.outcome === "held_entering_settled") ||
    guides.some(
      (guide) =>
        guide.held > 0 &&
        guide.before.paid > 0 &&
        guide.held <= guide.before.open &&
        !guides.some((other) => isSameMonth(other, guide) && other.number > guide.number),
    )
  );
}

function leavesTogether(guide: PlanGuide, items: PlanItem[]): boolean {
  if (guide.before.open <= 0 || guide.held <= guide.before.open) return false;
  const staying = items.filter(
    (item) =>
      STAYS_ON_GUIDE.has(item.outcome) &&
      item.competence === guide.month &&
      item.amounts.some(({ tax_id }) => tax_id === guide.tax_id),
  );
  return staying.length > 1;
}

function digestToApply(plan: RecomputePlan): string | null {
  return plan.items.some((item) => APPLIED.has(item.outcome)) ? plan.plan_digest : null;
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
  if (purchaseIds.length === 0) return { purchaseIds, planDigest: null, changed: [], kept: [], canForce: false };

  const plan = await simulate(purchaseIds);
  const forcible = canForce(plan);
  const holding = (row: PlanMonth) => (plan.guides ?? []).filter((guide) => guide.held > 0 && isSameMonth(guide, row));
  return {
    purchaseIds,
    planDigest: digestToApply(plan),
    changed: plan.months
      .filter((row) => row.payable_before !== row.payable_after)
      .map((row) => guideOf(row, row.payable_after)),
    kept: plan.months
      .filter((row) => row.held_difference !== 0)
      .map((row) => ({
        ...guideOf(row, row.payable_before + row.held_difference),
        settled: row.settled,
        reason: keptReason(row, plan.items),
        notice: forcible ? null : holding(row).map((guide) => guide.notice).filter(Boolean).join(" ") || null,
        together: holding(row).some((guide) => leavesTogether(guide, plan.items)),
      })),
    canForce: forcible,
  };
}

export function forcedPreviewOf(purchaseIds: string[], note: string, plan: RecomputePlan): ForcedPreview {
  const guides = plan.guides ?? [];
  const applied = plan.items.filter((item) => APPLIED.has(item.outcome));
  return {
    purchaseIds,
    planDigest: digestToApply(plan),
    note,
    changed: guides.filter(
      ({ before, after }) => before.original !== after.original || before.reversed !== after.reversed,
    ),
    kept: guides
      .filter((guide) => guide.held > 0)
      .map((guide) => ({ ...guide, together: leavesTogether(guide, plan.items) })),
    periodClosed: plan.items.some((item) => item.outcome === "held_period_closed"),
    onlyUndone: applied.every((item) => item.resolved === null),
  };
}
