import type { Card, Comparison, Formula, MetricLeaf, PlainFormula } from "../api/types";

type Part = Formula | Comparison;
type Leaf = Exclude<Formula, { args: unknown }>;

export function isMetric(formula: Formula): formula is MetricLeaf {
  return "metric" in formula;
}

function argsOf(part: Part): readonly Part[] {
  return "args" in part ? part.args : [];
}

export function leavesOf(formula: Part): Leaf[] {
  return "args" in formula ? argsOf(formula).flatMap(leavesOf) : [formula];
}

export function metricLeavesOf(formula: Formula): MetricLeaf[] {
  return leavesOf(formula).filter(isMetric);
}

export function depthOf(formula: Part): number {
  return 1 + Math.max(0, ...argsOf(formula).map(depthOf));
}

export function isPlainFormula(formula: Formula): formula is PlainFormula {
  return !("fn" in formula) && (!("op" in formula) || formula.args.every(isPlainFormula));
}

export function isFormulaCard(card: Pick<Card, "formula">): boolean {
  return "args" in card.formula;
}
