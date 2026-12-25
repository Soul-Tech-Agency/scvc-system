import type { Card, CardLeaf, Catalog, Comparison, Formula, MetricLeaf, PlainFormula } from "../api/types";
import { findProduct, metricParams } from "./metrics";
import { CURRENT_HARVEST } from "./rows";

type Part = Formula | Comparison;
type Leaf = Exclude<Formula, { args: unknown }>;

export function isMetric(formula: Formula): formula is MetricLeaf {
  return "metric" in formula;
}

export function isCardLeaf(formula: Formula): formula is CardLeaf {
  return "card" in formula;
}

export function answersByHarvest({ metric, params = {} }: MetricLeaf, catalog: Catalog | undefined): boolean {
  if (!params.product_id || params.season || !metricParams(metric, catalog).includes("harvest")) return false;
  const grain = findProduct(catalog, params.product_id)?.grain ?? params.harvest !== undefined;
  return grain && (params.harvest ?? CURRENT_HARVEST) === CURRENT_HARVEST;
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

export function depthOf(formula: Part, ofCard: (id: string) => number = () => 1): number {
  if ("card" in formula) return ofCard(formula.card);
  return 1 + Math.max(0, ...argsOf(formula).map((part) => depthOf(part, ofCard)));
}

export function isPlainFormula(formula: Formula): formula is PlainFormula {
  return !("fn" in formula) && !("card" in formula) && (!("op" in formula) || formula.args.every(isPlainFormula));
}

export function isFormulaCard(card: Pick<Card, "formula">): boolean {
  return "args" in card.formula || isCardLeaf(card.formula);
}
