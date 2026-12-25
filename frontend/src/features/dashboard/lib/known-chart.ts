import { isYearMonth } from "@/lib/month";

import type { BarNameCode, ChartCard, ChartColumn, ChartId, ChartNote, ChartPoint, ChartValue, ColumnsChart, NumberHistory } from "../api/chart-types";
import type { Card, LayoutCard } from "../api/types";
import { CHART_DEFINITIONS, chartUnit, columnCount, isKnownChart, type BarsDefinition } from "./chart-model";
import { hasOnly, isKnownCard } from "./known-card";
import { isDecimal, isKnownEnvelope, isListOf, isObject, isOneOf, type Fields } from "./known-value";
import { HISTORY_MONTHS, LAST_MONTH } from "./number-model";
import { CHART, CHART_NOTES } from "./texts";

const NOTES = { ...CHART_NOTES, offsets_included: "", company_stock: "" } satisfies Record<ChartNote, string>;
const NAME_CODES: Record<BarNameCode, true> = {
  personnel: true,
  no_partner: true,
  removed_partner: true,
  no_harvest: true,
  hidden: true,
};
const DAY = /^\d{4}-\d{2}-\d{2}$/;
const POINT_REASONS: Record<NonNullable<ChartPoint["reason"]>, true> = {
  no_account: true,
  no_priced_purchase: true,
  no_priced_sale: true,
  no_board_price: true,
  division_by_zero: true,
  too_large: true,
};
const HISTORY_UNITS = { brl: true, none: true };

const CARD_FIELDS = ["id", "kind", "title", "width", "ready", "grid", "model", "phone"];
const MONTHS: readonly unknown[] = [6, 12];

function areOptions(chart: ChartId, options: Fields): boolean {
  const definition = CHART_DEFINITIONS[chart];
  const { months, period, account_id: accountId, category_id: categoryId, product_id: productId, harvest, crop } = options;
  const isColumns = definition.shape === "columns";
  const takesMonths = isColumns && definition.columns === null;
  const takesPeriod = !isColumns && definition.hasPeriod;
  const takesAccount = isColumns && definition.takesAccount === true;
  return (
    hasOnly(options, ["months", "period", "account_id", "category_id", "product_id", "harvest", "crop"]) &&
    (takesMonths ? MONTHS.includes(months) : months === undefined) &&
    (takesPeriod ? isOneOf(CHART.period, period) : period === undefined) &&
    (accountId === undefined || (takesAccount && typeof accountId === "string")) &&
    (definition.takesProduct ? typeof productId === "string" : productId === undefined) &&
    (definition.takesCrop ? typeof crop === "string" : crop === undefined) &&
    (harvest === undefined ? definition.takesHarvest !== "required" : Boolean(definition.takesHarvest) && typeof harvest === "string") &&
    (chart === "category_by_month" ? typeof categoryId === "string" : categoryId === undefined)
  );
}

export function isKnownChartCard(card: LayoutCard): card is ChartCard {
  const { kind, title, width, ready, ...fields }: Fields = card;
  return (
    hasOnly(fields, CARD_FIELDS) &&
    kind === "chart" &&
    typeof title === "string" &&
    (width === 1 || width === 2 || width === 3) &&
    isObject(ready) &&
    hasOnly(ready, ["chart", "options"]) &&
    typeof ready.chart === "string" &&
    isKnownChart(ready.chart) &&
    isObject(ready.options) &&
    areOptions(ready.chart, ready.options)
  );
}

export function isSameChart(one: LayoutCard, other: LayoutCard): boolean {
  return isKnownChartCard(one) && isKnownChartCard(other) && JSON.stringify(one.ready) === JSON.stringify(other.ready);
}

export function isEditableCard(card: LayoutCard): card is Card | ChartCard {
  return isKnownCard(card) || isKnownChartCard(card);
}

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

function isName(name: unknown): boolean {
  return isObject(name) && (typeof name.text === "string" || isOneOf(NAME_CODES, name.code));
}

function isBar(bar: unknown): boolean {
  return isObject(bar) && typeof bar.key === "string" && isName(bar.name) && isDecimal(bar.value);
}

function isChosen(chosen: unknown, { takesProduct, takesHarvest }: (typeof CHART_DEFINITIONS)[ChartId]): boolean {
  if (!takesProduct && !takesHarvest) return true;
  return (
    isObject(chosen) &&
    (!takesProduct || isName(chosen.product)) &&
    (chosen.harvest === null ? takesHarvest !== "required" : isName(chosen.harvest))
  );
}

function isPeriod(period: unknown): boolean {
  return isObject(period) && [period.from, period.to].every((day) => typeof day === "string" && DAY.test(day));
}

function areBars({ ready }: ChartCard, chart: Fields, { hasPeriod, leavesOut }: BarsDefinition): boolean {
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
    (leftOut === 0 || (leavesOut === "smaller" && Number.isInteger(leftOut))) &&
    isListOf(withoutPrice, isName) &&
    (withoutPrice.length === 0 || leavesOut === "without_price")
  );
}

export function isKnownChartValue(card: ChartCard, answer: ChartValue): boolean {
  const { state, unit, chart }: Fields = answer;
  if (!isKnownChart(card.ready.chart) || !isKnownEnvelope(answer)) return false;
  if (state !== "ok") return true;
  const definition = CHART_DEFINITIONS[card.ready.chart];
  return (
    isObject(chart) &&
    unit === chartUnit(card.ready.chart) &&
    chart.shape === definition.shape &&
    typeof chart.empty === "boolean" &&
    isListOf(chart.notes, (note) => isOneOf(NOTES, note)) &&
    isChosen(chart.chosen, definition) &&
    (definition.shape === "columns"
      ? areColumns(chart, definition.series, columnCount(card.ready))
      : areBars(card, chart, definition))
  );
}

export function isKnownHistory(answer: ChartValue): answer is NumberHistory {
  const { state, unit, value, chart, comparison }: Fields = answer;
  if (!isKnownEnvelope(answer)) return false;
  if (state !== "ok") return true;
  if (
    !isOneOf(HISTORY_UNITS, unit) ||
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
