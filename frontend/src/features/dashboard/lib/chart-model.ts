import type { ChartCard, ChartColumn, ChartId, SeriesKey } from "../api/chart-types";
import type { FigureUnit } from "../api/types";
import type { Place } from "./grid/geometry";
import type { ModelSize } from "./number-model";

export type ChartModel = "chart_small" | "chart" | "chart_table" | "bars_top" | "bars";

type GrainDefinition = { unit?: FigureUnit; takesProduct?: boolean; takesCrop?: boolean; takesHarvest?: boolean | "required" };
type ColumnsDefinition = GrainDefinition & {
  shape: "columns";
  axis: "month" | "due" | "delay";
  series: readonly SeriesKey[];
  columns: number | null;
  takesAccount?: boolean;
};
export type BarsDefinition = GrainDefinition & {
  shape: "bars";
  hasPeriod: boolean;
  names: "categories" | "accounts" | "people" | "products" | "harvests" | "fields";
  leavesOut?: "smaller" | "without_price";
};

const GRAIN_MONTHS = { shape: "columns", axis: "month", columns: null, unit: "sc", takesProduct: true } as const;
const GRAIN_HARVEST_MONTHS = { ...GRAIN_MONTHS, takesHarvest: true } as const;
const FIELDS = { shape: "bars", hasPeriod: false, names: "fields", takesHarvest: "required", leavesOut: "smaller" } as const;

export const CHART_DEFINITIONS: Record<ChartId, ColumnsDefinition | BarsDefinition> = {
  money_in_and_out: { shape: "columns", axis: "month", series: ["money_in", "money_out"], columns: null, takesAccount: true },
  account_balance_by_month: { shape: "columns", axis: "month", series: ["balance"], columns: null, takesAccount: true },
  open_by_due_month: { shape: "columns", axis: "due", series: ["to_receive", "to_pay"], columns: 8 },
  money_left_by_month: { shape: "columns", axis: "month", series: ["left"], columns: null, takesAccount: true },
  expected_cash: { shape: "columns", axis: "due", series: ["expected"], columns: 7 },
  overdue_by_delay: { shape: "columns", axis: "delay", series: ["to_receive", "to_pay"], columns: 4 },
  expenses_by_month: { shape: "columns", axis: "month", series: ["expenses"], columns: null },
  category_by_month: { shape: "columns", axis: "month", series: ["category"], columns: null },
  expenses_by_category: { shape: "bars", hasPeriod: true, names: "categories" },
  income_by_category: { shape: "bars", hasPeriod: true, names: "categories" },
  balance_by_account: { shape: "bars", hasPeriod: false, names: "accounts" },
  paid_by_supplier: { shape: "bars", hasPeriod: true, names: "people" },
  receivable_by_client: { shape: "bars", hasPeriod: false, names: "people" },
  payable_by_supplier: { shape: "bars", hasPeriod: false, names: "people" },
  payable_by_category: { shape: "bars", hasPeriod: false, names: "categories" },
  grain_trades_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["bought", "sold"] },
  own_stock_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["stock"] },
  stock_by_product: { shape: "bars", hasPeriod: false, names: "products", unit: "sc", leavesOut: "smaller" },
  grain_trade_values_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["bought", "sold"], unit: "brl" },
  grain_average_prices_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["bought", "sold"], unit: "brl_per_sc" },
  board_price_by_month: { ...GRAIN_MONTHS, series: ["price"], unit: "brl_per_sc" },
  third_party_stock_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["stock"] },
  stock_by_harvest: { shape: "bars", hasPeriod: false, names: "harvests", unit: "sc", takesProduct: true },
  stock_at_board_price: { shape: "bars", hasPeriod: false, names: "products", leavesOut: "without_price" },
  farm_sales_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["sold"] },
  purchases_by_producer: { shape: "bars", hasPeriod: true, names: "people", unit: "sc", takesProduct: true },
  sales_by_buyer: { shape: "bars", hasPeriod: true, names: "people", unit: "sc", takesProduct: true },
  scale_movement_by_month: { ...GRAIN_MONTHS, series: ["weighed_in", "weighed_out"] },
  grain_losses_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["lost"] },
  input_purchases_by_month: { shape: "columns", axis: "month", series: ["inputs"], columns: null },
  harvested_by_month: {
    shape: "columns",
    axis: "month",
    series: ["harvested"],
    columns: null,
    unit: "sc",
    takesCrop: true,
    takesHarvest: true,
  },
  field_cost_per_hectare: { ...FIELDS, unit: "brl_per_ha" },
  withdrawals_by_month: { ...GRAIN_HARVEST_MONTHS, series: ["withdrawn"] },
  field_yield_per_hectare: { ...FIELDS, unit: "sc_per_ha" },
};

type Size = Pick<Place, "w" | "h">;

const MANY_COLUMNS = 8;
const WIDTH_FOR_MANY = 8;

export function isKnownChart(chart: string): chart is ChartId {
  return Object.hasOwn(CHART_DEFINITIONS, chart);
}

export function chartUnit(chart: ChartId): FigureUnit {
  return CHART_DEFINITIONS[chart].unit ?? "brl";
}

export function columnCount({ chart, options }: ChartCard["ready"]): number {
  const definition = CHART_DEFINITIONS[chart];
  return definition.shape === "columns" ? (definition.columns ?? options.months ?? 0) : 0;
}

export function chartModelSizes(ready: ChartCard["ready"]): ModelSize<ChartModel>[] {
  if (CHART_DEFINITIONS[ready.chart].shape === "bars") {
    return [
      { model: "bars", w: 6, h: 5 },
      { model: "bars_top", w: 4, h: 3 },
    ];
  }
  return [
    { model: "chart_table", w: 8, h: 6 },
    { model: "chart", w: columnCount(ready) > MANY_COLUMNS ? WIDTH_FOR_MANY : 6, h: 4 },
    { model: "chart_small", w: 4, h: 3 },
  ];
}

export function chartModels({ w, h }: Size, ready: ChartCard["ready"]): ChartModel[] {
  const sizes = chartModelSizes(ready);
  const models = sizes.filter((least) => w >= least.w && h >= least.h);
  return (models.length > 0 ? models : sizes.slice(-1)).map(({ model }) => model);
}

export function chartModel(place: Size, ready: ChartCard["ready"], chosen?: string): ChartModel {
  const models = chartModels(place, ready);
  return models.find((model) => model === chosen) ?? models[0];
}

export function currentColumn(columns: readonly ChartColumn[]): number {
  const inProgress = columns.findIndex((column) => column.in_progress);
  return inProgress >= 0 ? inProgress : Math.max(0, columns.findIndex((column) => column.kind === "month"));
}
