import { isYearMonth } from "@/lib/month";

import type { BarNameCode, ChartCard, ChartColumn, ChartNote, ChartValue, ColumnsChart, NumberHistory } from "../api/chart-types";
import { CHART_DEFINITIONS, columnCount, isKnownChart } from "./chart-model";
import { isDecimal, isKnownEnvelope, isListOf, isObject, isOneOf, type Fields } from "./known-value";
import { HISTORY_MONTHS, LAST_MONTH } from "./number-model";
import { CHART, CHART_NOTES } from "./texts";

const NOTES = { ...CHART_NOTES, offsets_included: "" } satisfies Record<ChartNote, string>;
const NAME_CODES: Record<BarNameCode, true> = { personnel: true, no_partner: true, hidden: true };
const DAY = /^\d{4}-\d{2}-\d{2}$/;
const POINT_REASONS = { no_account: true, too_large: true };

function isColumn(column: unknown): boolean {
  if (!isObject(column)) return false;
  switch (column.kind as ChartColumn["kind"]) {
    case "month":
      return isYearMonth(column.month as string) && typeof column.in_progress === "boolean";
    case "late":
      return isOneOf(CHART.delays, column.days);
    case "overdue":
    case "later":
      return true;
    default:
      return false;
  }
}

function isPoint(point: unknown): boolean {
  return (
    isObject(point) && (point.value === null ? isOneOf(POINT_REASONS, point.reason) : isDecimal(point.value))
  );
}

function areColumns({ columns, series }: Fields, keys: readonly string[], count: number): boolean {
  return (
    isListOf(columns, isColumn) &&
    columns.length > 0 &&
    columns.length === count &&
    isListOf(series, isObject) &&
    series.length === keys.length &&
    (series as Fields[]).every(
      ({ key, points }, index) =>
        key === keys[index] && isListOf(points, isPoint) && points.length === columns.length,
    )
  );
}

function hasCode(bar: unknown, code: BarNameCode): boolean {
  return isObject(bar) && isObject(bar.name) && bar.name.code === code;
}

function isBar(bar: unknown): boolean {
  return (
    isObject(bar) &&
    typeof bar.key === "string" &&
    isObject(bar.name) &&
    (typeof bar.name.text === "string" || isOneOf(NAME_CODES, bar.name.code)) &&
    isDecimal(bar.value)
  );
}

function isPeriod(period: unknown): boolean {
  return isObject(period) && [period.from, period.to].every((day) => typeof day === "string" && DAY.test(day));
}

function areBars({ ready }: ChartCard, chart: Fields, hasPeriod: boolean): boolean {
  const { bars, rest, total, period, notes, left_out: leftOut, without_price: withoutPrice } = chart;
  const isPayrollHidden =
    (isListOf(notes, () => true) && notes.includes("payroll_hidden")) ||
    (isObject(total) && total.kind === "without_personnel");
  const mayShowPayroll = ready.chart === "expenses_by_category" && !isPayrollHidden;
  return (
    isListOf(bars, isBar) &&
    (bars.length > 0 || chart.empty === true) &&
    (mayShowPayroll || !bars.some((bar) => hasCode(bar, "personnel"))) &&
    (rest === null || (isObject(rest) && Number.isInteger(rest.count) && isDecimal(rest.value))) &&
    (total === null || (isObject(total) && isOneOf(CHART.total, total.kind) && isDecimal(total.value))) &&
    (hasPeriod ? isPeriod(period) && isOneOf(CHART.period, ready.options.period) : period === null) &&
    leftOut === 0 &&
    Array.isArray(withoutPrice) &&
    withoutPrice.length === 0
  );
}

export function isKnownChartValue(card: ChartCard, answer: ChartValue): boolean {
  const { state, unit, chart }: Fields = answer;
  if (!isKnownChart(card.ready.chart) || !isKnownEnvelope(answer)) return false;
  if (state !== "ok") return true;
  const definition = CHART_DEFINITIONS[card.ready.chart];
  return (
    isObject(chart) &&
    unit === "brl" &&
    chart.shape === definition.shape &&
    typeof chart.empty === "boolean" &&
    isListOf(chart.notes, (note) => isOneOf(NOTES, note)) &&
    (definition.shape === "columns"
      ? areColumns(chart, definition.series, columnCount(card.ready))
      : areBars(card, chart, definition.hasPeriod))
  );
}

export function isKnownHistory(answer: NumberHistory): boolean {
  const { state, unit, value, chart, comparison }: Fields = answer;
  if (!isKnownEnvelope(answer)) return false;
  if (state !== "ok") return true;
  if (
    unit !== "brl" ||
    value === null ||
    !isObject(chart) ||
    chart.shape !== "columns" ||
    typeof chart.empty !== "boolean" ||
    !isListOf(chart.notes, (note) => isOneOf(NOTES, note)) ||
    !areColumns(chart, ["value"], HISTORY_MONTHS)
  ) {
    return false;
  }
  const { columns, series } = chart as unknown as ColumnsChart;
  if (!columns.every(({ kind, in_progress: isCurrent }, index) => kind === "month" && isCurrent === (index === LAST_MONTH + 1))) {
    return false;
  }
  return (
    comparison === null ||
    (isObject(comparison) &&
      isDecimal(comparison.difference) &&
      comparison.month === columns[LAST_MONTH].month &&
      comparison.value === series[0].points[LAST_MONTH].value)
  );
}
