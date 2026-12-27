import { filterOptions } from "@/components/shared/option-combobox";

import type { ChartCard, ChartId, ReadyChart } from "../api/chart-types";
import type { Card, Catalog, LayoutCard } from "../api/types";
import {
  chartDefaults,
  choiceToReady,
  drawableCharts,
  goneChoices,
  readyToChoice,
  suggestedChartTitle,
  type ChartChoice,
  type ReadableChoices,
} from "./chart-choice";
import { CHART_DEFINITIONS } from "./chart-model";
import { DEFAULT_WIDTH, formToCard, formToChart } from "./form-values";
import { isMetric } from "./leaves";
import { MAX_TITLE } from "./limits";
import { groupedMetrics, METRIC_GROUPS, metricUnitText, type MetricGroup } from "./metrics";
import { changeMetric, leafOfTerm, newMeasure, termOfLeaf } from "./rows";
import { BUILDER, CHART_TITLES, EDIT_GRID, EDITOR } from "./texts";
import { suggestedTitle, titleLength } from "./title";
import { filterErrors, type Readable } from "./validation";

export type GalleryItem = {
  id: string;
  label: string;
  detail: string;
  chart?: ChartId;
  card: (cardId: string) => LayoutCard;
};
export type GalleryGroup = { id: string; label: string | null; items: readonly GalleryItem[] };

const CHART_GROUPS: Partial<Record<ChartId, MetricGroup>> = {
  own_stock_by_month: "stock",
  stock_by_product: "stock",
  stock_by_harvest: "stock",
  stock_at_board_price: "stock",
  third_party_stock_by_month: "stock",
  grain_losses_by_month: "stock",
  grain_trades_by_month: "trades",
  grain_trade_values_by_month: "trades",
  grain_average_prices_by_month: "trades",
  farm_sales_by_month: "trades",
  purchases_by_producer: "trades",
  sales_by_buyer: "trades",
  board_price_by_month: "board",
  scale_movement_by_month: "board",
  withdrawals_by_month: "stock",
  harvested_by_month: "field",
  field_cost_per_hectare: "field",
  field_yield_per_hectare: "field",
};

function newNumber(metric: string, catalog: Catalog, cardId: string): Card {
  const formula = leafOfTerm(changeMetric(newMeasure(), metric, catalog), catalog);
  return formToCard(cardId, { title: suggestedTitle(formula, catalog), width: "1", format: "auto" }, formula);
}

export function newChart(choice: ChartChoice, catalog: Catalog, cardId: string): ChartCard {
  const look = { title: suggestedChartTitle(choice, catalog), width: DEFAULT_WIDTH.chart, format: "auto" } as const;
  return formToChart(cardId, look, choiceToReady(choice) as ReadyChart);
}

export function galleryGroups(catalog: Catalog): GalleryGroup[] {
  const numbers = groupedMetrics(catalog.metrics);
  const charts = drawableCharts(catalog);
  return [...METRIC_GROUPS, { id: "others", label: null }]
    .map(({ id, label }) => ({
      id,
      label,
      items: [
        ...(numbers.find((group) => group.id === id)?.metrics ?? []).map((metric) => ({
          id: metric.id,
          label: metric.name,
          detail: metricUnitText(metric),
          card: (cardId: string) => newNumber(metric.id, catalog, cardId),
        })),
        ...charts
          .filter((chart) => (CHART_GROUPS[chart] ?? "money") === id)
          .map((chart) => ({
            id: chart,
            label: CHART_TITLES[chart],
            detail: EDIT_GRID.kinds[CHART_DEFINITIONS[chart].shape],
            chart,
            card: (cardId: string) => newChart(chartDefaults(chart, catalog), catalog, cardId),
          })),
      ],
    }))
    .filter(({ items }) => items.length > 0);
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

export function chartProblem(card: ChartCard, catalog: Catalog, readable: ReadableChoices): string | null {
  return Object.values(goneChoices(readyToChoice(card), catalog, readable)).at(0) ?? null;
}

export function titleProblem({ title }: Pick<Card, "title">): string | null {
  const length = titleLength(title.trim());
  if (length === 0) return EDITOR.titleRequired;
  return length > MAX_TITLE ? EDITOR.titleTooLong : null;
}
