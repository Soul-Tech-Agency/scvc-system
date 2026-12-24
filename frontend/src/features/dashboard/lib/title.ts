import type { Catalog } from "../api/types";
import { MAX_TITLE } from "./limits";
import { findProduct, metricName } from "./metrics";
import { CURRENT_HARVEST, readsHarvest, rowsAreAlone, type Row } from "./rows";

export function titleLength(title: string): number {
  return [...title].length;
}

export function cutText(text: string, limit: number): string {
  const characters = [...text];
  return characters.length > limit ? `${characters.slice(0, limit - 1).join("")}…` : text;
}

export function suggestedTitle(rows: readonly Row[], catalog: Catalog): string {
  const [first] = rows;
  if (rows.length !== 1 || !rowsAreAlone(rows) || first.term.kind !== "metric" || !first.term.metric) return "";
  const { metric, filters } = first.term;
  const fixedHarvest =
    readsHarvest(first.term, catalog) && filters.harvest !== CURRENT_HARVEST
      ? catalog.harvests.find((harvest) => harvest.id === filters.harvest)?.name
      : undefined;
  const parts = [metricName(metric, catalog), findProduct(catalog, filters.productId)?.name, fixedHarvest];
  return cutText(parts.filter(Boolean).join(" · "), MAX_TITLE);
}
