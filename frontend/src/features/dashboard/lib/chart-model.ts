import type { ChartCard, ChartColumn, ChartId, SeriesKey } from "../api/chart-types";
import type { Place } from "./grid/geometry";

export type ChartModel = "chart_small" | "chart" | "chart_table" | "bars_top" | "bars";

type ColumnsDefinition = {
  shape: "columns";
  axis: "month" | "due" | "delay";
  series: readonly SeriesKey[];
  columns: number | null;
  takesAccount?: boolean;
};
type BarsDefinition = { shape: "bars"; hasPeriod: boolean; names: "categories" | "accounts" | "people" };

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
};

type Size = Pick<Place, "w" | "h">;

const MANY_COLUMNS = 8;
const WIDTH_FOR_MANY = 8;

export function isKnownChart(chart: string): chart is ChartId {
  return Object.hasOwn(CHART_DEFINITIONS, chart);
}

export function columnCount({ chart, options }: ChartCard["ready"]): number {
  const definition = CHART_DEFINITIONS[chart];
  return definition.shape === "columns" ? (definition.columns ?? options.months ?? 0) : 0;
}

export function chartModels({ w, h }: Size, ready: ChartCard["ready"]): ChartModel[] {
  if (CHART_DEFINITIONS[ready.chart].shape === "bars") {
    return w >= 6 && h >= 5 ? ["bars", "bars_top"] : ["bars_top"];
  }
  const models: ChartModel[] = ["chart_small"];
  if (columnCount(ready) > MANY_COLUMNS && w < WIDTH_FOR_MANY) return models;
  if (w >= 6 && h >= 4) models.unshift("chart");
  if (w >= 8 && h >= 6) models.unshift("chart_table");
  return models;
}

export function chartModel(place: Size, ready: ChartCard["ready"], chosen?: string): ChartModel {
  const models = chartModels(place, ready);
  return models.find((model) => model === chosen) ?? models[0];
}

export function currentColumn(columns: readonly ChartColumn[]): number {
  const inProgress = columns.findIndex((column) => column.in_progress);
  return inProgress >= 0 ? inProgress : Math.max(0, columns.findIndex((column) => column.kind === "month"));
}
