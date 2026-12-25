import type { Card, CardValue, Catalog, CatalogMetric, LayoutCard } from "../api/types";
import type { Place } from "./grid/geometry";
import { isCardLeaf, isMetric, leavesOf } from "./leaves";
import { catalogMetric } from "./metrics";
import { reachedFrom } from "./references";

export type NumberModel = "number" | "number_details" | "number_comparison" | "number_chart";

const WITH_PAST_VALUES = "finance.account_balance";

export const HISTORY_MONTHS = 6;
export const LAST_MONTH = HISTORY_MONTHS - 2;

type Reads = CatalogMetric & { reads?: readonly string[] };

export function hasPastValues(
  card: Pick<Card, "formula" | "format">,
  catalog: Catalog | undefined,
  cards: readonly LayoutCard[] = [],
): boolean {
  const metric: Reads | null = catalogMetric(catalog, WITH_PAST_VALUES);
  if (card.format === "percent" || !metric?.reads?.includes("month_end")) return false;
  const used = reachedFrom(card.formula, cards);
  const leaves = [card, ...used].flatMap(({ formula }) => leavesOf(formula));
  return (
    leaves.some(isMetric) &&
    leaves.every((leaf) => {
      if (isCardLeaf(leaf)) return used.some(({ id }) => id === leaf.card);
      return !isMetric(leaf) || leaf.metric === WITH_PAST_VALUES;
    })
  );
}

export function numberModel(
  { w, h }: Pick<Place, "w" | "h">,
  hasHistory: boolean,
  chosen?: string,
): NumberModel {
  const models: NumberModel[] = ["number"];
  if (w >= 4) models.unshift("number_details");
  if (hasHistory && w >= 4 && h >= 3) models.unshift("number_comparison");
  if (hasHistory && w >= 6 && h >= 4) models.unshift("number_chart");
  return models.find((model) => model === chosen) ?? models[0];
}

export function showsHistory(model: NumberModel | null, value: CardValue | null): model is "number_comparison" | "number_chart" {
  return (model === "number_comparison" || model === "number_chart") && value?.state === "ok" && value.unit === "brl";
}
