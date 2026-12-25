import { isYearMonth } from "@/lib/month";

import type { ChartCard, ChartColumn, ChartNote, ChartValue } from "../api/chart-types";
import { CHART_DEFINITIONS, columnCount } from "./chart-model";
import { isDecimal, isKnownEnvelope, isListOf, isObject, isOneOf, type Fields } from "./known-value";
import { CHART, CHART_NOTES } from "./texts";

const NOTES = { ...CHART_NOTES, offsets_included: "" } satisfies Record<ChartNote, string>;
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

export function isKnownChartValue({ ready }: ChartCard, answer: ChartValue): boolean {
  const { state, unit, chart }: Fields = answer;
  if (!Object.hasOwn(CHART_DEFINITIONS, ready.chart) || !isKnownEnvelope(answer)) return false;
  if (state !== "ok") return true;
  if (!isObject(chart) || unit !== "brl") return false;
  const { shape, empty, notes, columns, series } = chart;
  const keys = CHART_DEFINITIONS[ready.chart].series;
  return (
    shape === "columns" &&
    typeof empty === "boolean" &&
    isListOf(notes, (note) => isOneOf(NOTES, note)) &&
    isListOf(columns, isColumn) &&
    columns.length > 0 &&
    columns.length === columnCount(ready) &&
    isListOf(series, isObject) &&
    series.length === keys.length &&
    (series as Fields[]).every(
      ({ key, points }, index) =>
        key === keys[index] && isListOf(points, isPoint) && points.length === columns.length,
    )
  );
}
