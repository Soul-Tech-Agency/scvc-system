import { isYearMonth } from "@/lib/month";

import type { ChartCard, ChartColumn, ChartNote, ChartValue, SeriesKey } from "../api/types";
import { CHART_DEFINITIONS, rowsOf } from "./charts";
import { isDecimal, isKnownEnvelope, isListOf, isObject, isOneOf, type Fields } from "./known-value";
import { CHART, NOTES, SERIES } from "./texts";

const NOTE_CODES: Record<ChartNote, true> = {
  ...(Object.fromEntries(Object.keys(NOTES).map((code) => [code, true])) as Record<keyof typeof NOTES, true>),
  offsets_included: true,
};
const POINT_REASONS = { no_account: true, too_large: true };
const TOTAL_KINDS = { all: true, without_personnel: true };
const SERIES_OF: Record<ChartCard["ready"]["chart"], readonly SeriesKey[]> = {
  money_in_and_out: ["money_in", "money_out"],
  account_balance_by_month: ["balance"],
  open_by_due_month: ["to_receive", "to_pay"],
  expenses_by_category: [],
  money_left_by_month: ["left"],
  expected_cash: ["expected"],
  balance_by_account: [],
  overdue_by_delay: ["to_receive", "to_pay"],
  income_by_category: [],
  expenses_by_month: ["expenses"],
  category_by_month: ["category"],
};
const CALENDAR_DATE = /^\d{4}-\d{2}-\d{2}$/;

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

function isName(name: unknown): boolean {
  return isObject(name) && (typeof name.text === "string" || name.code === "personnel");
}

function isBar(bar: unknown): boolean {
  return isObject(bar) && typeof bar.key === "string" && isName(bar.name) && isDecimal(bar.value);
}

function areColumns(card: ChartCard, chart: Fields): boolean {
  const { columns, series } = chart;
  const keys = SERIES_OF[card.ready.chart];
  return (
    isListOf(columns, isColumn) &&
    columns.length === rowsOf(card.ready) &&
    Array.isArray(series) &&
    series.length === keys.length &&
    keys.every((key, index) => {
      const one: unknown = series[index];
      return (
        isObject(one) &&
        one.key === key &&
        isOneOf(SERIES, key) &&
        isListOf(one.points, isPoint) &&
        one.points.length === columns.length
      );
    })
  );
}

function areBars(card: ChartCard, chart: Fields): boolean {
  const { bars, rest, total, period, left_out: leftOut, without_price: withoutPrice } = chart;
  const hasPeriod = CHART_DEFINITIONS[card.ready.chart].axis === "period";
  const isDate = (date: unknown) => typeof date === "string" && CALENDAR_DATE.test(date);
  return (
    isListOf(bars, isBar) &&
    (rest === null || (isObject(rest) && typeof rest.count === "number" && isDecimal(rest.value))) &&
    (total === null || (isObject(total) && isOneOf(TOTAL_KINDS, total.kind) && isDecimal(total.value))) &&
    (hasPeriod ? isObject(period) && isDate(period.from) && isDate(period.to) : period === null) &&
    leftOut === 0 &&
    Array.isArray(withoutPrice) &&
    withoutPrice.length === 0
  );
}

export function isKnownChartValue(card: ChartCard, answer: ChartValue): boolean {
  const { chart, unit }: Fields = answer;
  if (!isKnownEnvelope(answer)) return false;
  if (answer.state !== "ok") return true;
  if (!isObject(chart) || unit !== "brl" || typeof chart.empty !== "boolean") return false;
  const { shape } = CHART_DEFINITIONS[card.ready.chart];
  return (
    chart.shape === shape &&
    isListOf(chart.notes, (note) => isOneOf(NOTE_CODES, note)) &&
    (shape === "columns" ? areColumns(card, chart) : areBars(card, chart))
  );
}
