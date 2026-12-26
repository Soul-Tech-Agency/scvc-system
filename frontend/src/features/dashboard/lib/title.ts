import type { Catalog, Formula } from "../api/types";
import { isMetric } from "./leaves";
import { MAX_TITLE } from "./limits";
import { findProduct, metricName } from "./metrics";

export function titleLength(title: string): number {
  return [...title].length;
}

export function cutText(text: string, limit: number): string {
  const characters = [...text];
  return characters.length > limit ? `${characters.slice(0, limit - 1).join("")}…` : text;
}

export function suggestedTitle(formula: Formula, catalog: Catalog): string {
  if (!isMetric(formula)) return "";
  const { metric, params = {} } = formula;
  const parts = [
    metricName(metric, catalog),
    findProduct(catalog, params.product_id)?.name,
    catalog.harvests.find((harvest) => harvest.id === params.harvest)?.name,
  ];
  return cutText(parts.filter(Boolean).join(" · "), MAX_TITLE);
}
