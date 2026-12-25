import type { ChartCard, ChartColumn, ChartId, SeriesKey } from "../api/chart-types";
import type { Place } from "./grid/geometry";

export type ChartModel = "chart_small" | "chart" | "chart_table";

type ChartDefinition = {
  axis: "month" | "due" | "delay";
  series: readonly SeriesKey[];
  columns: number | null;
  takesAccount?: boolean;
};

export const CHART_DEFINITIONS: Record<ChartId, ChartDefinition> = {
  money_in_and_out: { axis: "month", series: ["money_in", "money_out"], columns: null, takesAccount: true },
  account_balance_by_month: { axis: "month", series: ["balance"], columns: null, takesAccount: true },
  open_by_due_month: { axis: "due", series: ["to_receive", "to_pay"], columns: 8 },
  money_left_by_month: { axis: "month", series: ["left"], columns: null, takesAccount: true },
  expected_cash: { axis: "due", series: ["expected"], columns: 7 },
  overdue_by_delay: { axis: "delay", series: ["to_receive", "to_pay"], columns: 4 },
  expenses_by_month: { axis: "month", series: ["expenses"], columns: null },
  category_by_month: { axis: "month", series: ["category"], columns: null },
};

const RICHEST_FIRST: readonly { model: ChartModel; w: number; h: number }[] = [
  { model: "chart_table", w: 8, h: 6 },
  { model: "chart", w: 6, h: 4 },
];
const MANY_COLUMNS = 8;
const WIDTH_FOR_MANY = 8;

export function columnCount({ chart, options }: ChartCard["ready"]): number {
  return CHART_DEFINITIONS[chart].columns ?? options.months ?? 0;
}

export function chartModel(place: Pick<Place, "w" | "h">, columns: number, chosen?: string): ChartModel {
  const fitting = RICHEST_FIRST.filter(
    ({ w, h }) => place.w >= (columns > MANY_COLUMNS ? Math.max(w, WIDTH_FOR_MANY) : w) && place.h >= h,
  ).map(({ model }) => model);
  const offered: ChartModel[] = [...fitting, "chart_small"];
  return offered.find((model) => model === chosen) ?? offered[0];
}

export function currentColumn(columns: readonly ChartColumn[]): number {
  const inProgress = columns.findIndex((column) => column.in_progress);
  return inProgress >= 0 ? inProgress : Math.max(0, columns.findIndex((column) => column.kind === "month"));
}
