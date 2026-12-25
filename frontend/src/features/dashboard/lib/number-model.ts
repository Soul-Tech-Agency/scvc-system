import type { Card, CardValue, Catalog, CatalogMetric } from "../api/types";
import type { Place } from "./grid/geometry";
import { metricLeavesOf } from "./leaves";
import { catalogMetric } from "./metrics";

export type NumberModel = "number" | "number_details" | "number_comparison" | "number_chart";

const WITH_PAST_VALUES = "finance.account_balance";

export const HISTORY_MONTHS = 6;
export const LAST_MONTH = HISTORY_MONTHS - 2;

type Reads = CatalogMetric & { reads?: readonly string[] };

export function hasPastValues(card: Pick<Card, "formula" | "format">, catalog: Catalog | undefined): boolean {
  const leaves = metricLeavesOf(card.formula);
  const metric: Reads | null = catalogMetric(catalog, WITH_PAST_VALUES);
  return (
    leaves.length > 0 &&
    leaves.every((leaf) => leaf.metric === WITH_PAST_VALUES) &&
    card.format !== "percent" &&
    metric?.reads?.includes("month_end") === true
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
