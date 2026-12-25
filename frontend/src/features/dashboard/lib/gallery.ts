import { filterOptions } from "@/components/shared/option-combobox";

import type { Card, Catalog, LayoutCard } from "../api/types";
import { formToCard } from "./form-values";
import { isMetric } from "./leaves";
import { MAX_TITLE } from "./limits";
import { groupedMetrics, metricUnitText } from "./metrics";
import { changeMetric, leafOfTerm, newMeasure, termOfLeaf } from "./rows";
import { BUILDER, EDIT_GRID, EDITOR } from "./texts";
import { suggestedTitle, titleLength } from "./title";
import { filterErrors, type Readable } from "./validation";

export type GalleryItem = { id: string; label: string; detail: string; card: (cardId: string) => LayoutCard };
export type GalleryGroup = { id: string; label: string | null; items: readonly GalleryItem[] };

function newNumber(metric: string, catalog: Catalog, cardId: string): Card {
  const formula = leafOfTerm(changeMetric(newMeasure(), metric, catalog), catalog);
  return formToCard(cardId, { title: suggestedTitle(formula, catalog), width: "1", format: "auto" }, formula);
}

export function galleryGroups(catalog: Catalog): GalleryGroup[] {
  return groupedMetrics(catalog.metrics).map(({ id, label, metrics }) => ({
    id,
    label,
    items: metrics.map((metric) => ({
      id: metric.id,
      label: metric.name,
      detail: metricUnitText(metric),
      card: (cardId) => newNumber(metric.id, catalog, cardId),
    })),
  }));
}

export function searchGallery(groups: readonly GalleryGroup[], query: string): GalleryGroup[] {
  return groups
    .map((group) => ({ ...group, items: filterOptions(group.items, query) }))
    .filter(({ items }) => items.length > 0);
}

export function filterProblem(card: Card, catalog: Catalog, readable: Readable): string | null {
  if (!isMetric(card.formula)) return null;
  const [problem] = filterErrors(termOfLeaf(card.formula, true), true, catalog, readable).values();
  if (problem === BUILDER.productRequired) return EDIT_GRID.missingProduct(card.title.trim());
  return problem ?? null;
}

export function titleProblem({ title }: Card): string | null {
  const length = titleLength(title.trim());
  if (length === 0) return EDITOR.titleRequired;
  return length > MAX_TITLE ? EDITOR.titleTooLong : null;
}
