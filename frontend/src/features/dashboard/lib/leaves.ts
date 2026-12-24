import type { Card, Formula, MetricLeaf } from "../api/types";

export function isMetric(formula: Formula): formula is MetricLeaf {
  return "metric" in formula;
}

export function leavesOf(formula: Formula): Formula[] {
  return "op" in formula ? formula.args.flatMap(leavesOf) : [formula];
}

export function metricLeavesOf(formula: Formula): MetricLeaf[] {
  return leavesOf(formula).filter(isMetric);
}

export function isFormulaCard(card: Pick<Card, "formula">): boolean {
  return "op" in card.formula;
}
