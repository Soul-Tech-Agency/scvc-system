import { filterOptions } from "@/components/shared/option-combobox";
import { harvestSeasonLabel } from "@/components/shared/harvest-select";
import { formatCalendarPeriod } from "@/lib/formatters";
import { normalizeSearch } from "@/lib/normalize-search";

import type { Catalog, FigureLeaf, FunctionName, MetricLeaf } from "../../api/types";
import { isMetric } from "../leaves";
import { findProduct, groupedMetrics, metricUnitText, requiresProduct, takesOnlyGrain } from "../metrics";
import {
  changeMetric,
  changeProduct,
  CURRENT_HARVEST,
  firstRows,
  readsHarvest,
  rowsToFormula,
  type MeasureTerm,
} from "../rows";
import { cardLabel, unsavedFor, usableCards, type Board } from "../references";
import { BUILDER, SEASONS } from "../texts";
import { spokenValue } from "../value-text";
import { FUNCTIONS } from "./functions";
import type { NamedFigure } from "./parse";
import { FIGURE_WORDS, FORMULA_BAR } from "./texts";

export type Step = { kind: "metric" } | { kind: "product" | "harvest"; term: MeasureTerm };
export type Suggestion = { id: string; label: string; detail?: string; next: Step | FigureLeaf | { fn: FunctionName } };

export const STEP_TEXTS: Record<Step["kind"], { label: string; empty: string; count: (count: number) => string }> = {
  metric: { label: FORMULA_BAR.choose, empty: BUILDER.noMeasure, count: FORMULA_BAR.optionCount },
  product: { label: BUILDER.chooseProduct, empty: BUILDER.noProduct, count: BUILDER.productCount },
  harvest: { label: BUILDER.chooseHarvest, empty: "", count: FORMULA_BAR.optionCount },
};

export function leafOfTerm(term: MeasureTerm, catalog: Catalog): MetricLeaf {
  const formula = rowsToFormula([{ key: "", op: "add", term }], catalog);
  if (!isMetric(formula)) throw new TypeError("A measure is one figure");
  return formula;
}

function metricSuggestions(catalog: Catalog): Suggestion[] {
  const newTerm = firstRows()[0].term as MeasureTerm;
  return groupedMetrics(catalog.metrics)
    .flatMap((group) => group.metrics)
    .map((metric): Suggestion => {
      const term = changeMetric(newTerm, metric.id, catalog);
      return {
        id: metric.id,
        label: metric.name,
        detail: metricUnitText(metric),
        next: requiresProduct(metric.id, catalog) ? { kind: "product", term } : leafOfTerm(term, catalog),
      };
    });
}

function productSuggestions(term: MeasureTerm, catalog: Catalog): Suggestion[] {
  return catalog.products
    .filter((product) => product.grain || !takesOnlyGrain(term.metric ?? ""))
    .map((product): Suggestion => {
      const chosen = changeProduct(term, product.id, catalog);
      return {
        id: product.id,
        label: product.name,
        detail: product.unit_label,
        next: readsHarvest(chosen, catalog) ? { kind: "harvest", term: chosen } : leafOfTerm(chosen, catalog),
      };
    });
}

function harvestSuggestions(term: MeasureTerm, catalog: Catalog, alone: boolean): Suggestion[] {
  const leafWith = (filters: Partial<MeasureTerm["filters"]>) =>
    leafOfTerm({ ...term, filters: { ...term.filters, ...filters } }, catalog);
  const crop = findProduct(catalog, term.filters.productId)?.crop;
  return [
    ...(alone ? [{ id: "all", label: BUILDER.allSeasons, next: leafWith({ season: "all" }) }] : []),
    ...SEASONS.map((season) => ({
      id: season.value,
      label: `${BUILDER.currentHarvest}, ${season.label}`,
      next: leafWith({ harvest: CURRENT_HARVEST, season: season.value }),
    })),
    ...catalog.harvests
      .filter((harvest) => harvest.crop === crop)
      .sort((one, other) => other.starts_on.localeCompare(one.starts_on))
      .map((harvest) => ({
        id: harvest.id,
        label: harvest.name,
        detail: [formatCalendarPeriod(harvest.starts_on, harvest.ends_on), harvestSeasonLabel(harvest)]
          .filter(Boolean)
          .join(" · "),
        next: leafWith({ harvest: harvest.id }),
      })),
  ];
}

function functionSuggestions(query: string): Suggestion[] {
  return FUNCTIONS.filter(({ name }) => normalizeSearch(name).startsWith(normalizeSearch(query))).map(
    ({ fn, name, help }) => ({ id: `function-${fn}`, label: name, detail: help, next: { fn } }),
  );
}

function cardSuggestions(board: Board, catalog: Catalog): Suggestion[] {
  return usableCards(board, catalog).map((card) => {
    const isStale = unsavedFor({ card: card.id }, board).length > 0;
    const value = isStale ? undefined : board.values?.find(({ id }) => id === card.id);
    return {
      id: card.id,
      label: FIGURE_WORDS.card(cardLabel(card.id, board.cards) ?? ""),
      detail: value && spokenValue(card, value, catalog),
      next: { card: card.id },
    };
  });
}

export function suggestionsFor(
  step: Step,
  query: string,
  catalog: Catalog,
  alone: boolean,
  board?: Board,
): readonly Suggestion[] {
  if (step.kind === "metric") {
    const metrics = filterOptions(metricSuggestions(catalog), query);
    const functions = functionSuggestions(query);
    const cards = board ? filterOptions(cardSuggestions(board, catalog), query) : [];
    return query.trim() ? [...functions, ...metrics, ...cards] : [...metrics, ...functions, ...cards];
  }
  if (step.kind === "product") return filterOptions(productSuggestions(step.term, catalog), query);
  return filterOptions(harvestSuggestions(step.term, catalog, alone), query);
}

export function plainFigures(catalog: Catalog): NamedFigure[] {
  return metricSuggestions(catalog).flatMap(({ label, next }) => ("metric" in next ? [{ name: label, leaf: next }] : []));
}
