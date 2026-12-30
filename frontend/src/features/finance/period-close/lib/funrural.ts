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

const MOVE = "move";
const APPLIED = new Set([MOVE, "pending_cleared", "competence_only"]);
const KEPT_REASONS: Record<string, KeptReason> = {
  held_leaving_settled: "other_paid",
  held_entering_settled: "other_paid",
  emptying_settled_month: "other_paid",
  held_period_closed: "month_closed",
  held_installments: "installments",
};

function keyOf(taxId: string, month: string): string {
  return `${taxId}|${month}`;
}

function guideOf(month: PlanMonth, after: number): FunruralGuide {
  return {
    key: keyOf(month.tax_id, month.month),
    tax: month.tax_name ?? "Imposto",
    month: month.month.slice(0, 7),
    before: month.payable_before,
    after,
  };
}

function changesPaidGuide(month: PlanMonth): boolean {
  return (
    month.settled > 0 &&
    (month.payable_before !== month.payable_after || month.withheld_before !== month.withheld_after)
  );
}

function sidesOf(item: PlanItem): { key: string; delta: number }[] {
  return item.amounts.flatMap(({ tax_id, amount }) => [
    { key: keyOf(tax_id, item.competence), delta: -amount },
    ...(item.resolved ? [{ key: keyOf(tax_id, item.resolved), delta: amount }] : []),
  ]);
}

function keptGuides(items: { item: PlanItem; reason: KeptReason }[], months: PlanMonth[]): KeptGuide[] {
  const kept = new Map<string, { delta: number; reason: KeptReason }>();
  for (const { item, reason } of items) {
    for (const { key, delta } of sidesOf(item)) {
      const row = kept.get(key);
      kept.set(key, { delta: (row?.delta ?? 0) + delta, reason: row?.reason ?? reason });
    }
  }
  return months.flatMap((month) => {
    const row = kept.get(keyOf(month.tax_id, month.month));
    if (!row || row.delta === 0) return [];
    const reason = month.settled > 0 ? "paid" : row.reason;
    return [{ ...guideOf(month, month.payable_before + row.delta), settled: month.settled, reason }];
  });
}

export async function previewFunrural(
  month: string,
  simulate: (purchaseIds?: string[]) => Promise<RecomputePlan>,
): Promise<FunruralPreview> {
  const competence = `${month}-01`;
  const company = await simulate();
  let purchaseIds = company.items
    .filter((item) => item.competence === competence || item.resolved === competence)
    .map((item) => item.purchase_id);
  if (purchaseIds.length === 0) return { purchaseIds, planDigest: null, changed: [], kept: [] };

  let plan = await simulate(purchaseIds);
  const months = plan.months;
  const kept: { item: PlanItem; reason: KeptReason }[] = [];
  for (;;) {
    const paid = new Set(plan.months.filter(changesPaidGuide).map((row) => keyOf(row.tax_id, row.month)));
    const refused = plan.items.filter(
      (item) => item.outcome === MOVE && sidesOf(item).some(({ key }) => paid.has(key)),
    );
    if (refused.length === 0) break;
    kept.push(...refused.map((item) => ({ item, reason: "other_paid" as const })));
    const refusedIds = new Set(refused.map((item) => item.purchase_id));
    purchaseIds = purchaseIds.filter((id) => !refusedIds.has(id));
    if (purchaseIds.length === 0) {
      return { purchaseIds, planDigest: null, changed: [], kept: keptGuides(kept, months) };
    }
    plan = await simulate(purchaseIds);
  }

  for (const item of plan.items) {
    const reason = KEPT_REASONS[item.outcome];
    if (reason) kept.push({ item, reason });
  }
  return {
    purchaseIds,
    planDigest: plan.items.some((item) => APPLIED.has(item.outcome)) ? plan.plan_digest : null,
    changed: plan.months
      .filter((row) => row.payable_before !== row.payable_after)
      .map((row) => guideOf(row, row.payable_after)),
    kept: keptGuides(kept, months),
  };
}
