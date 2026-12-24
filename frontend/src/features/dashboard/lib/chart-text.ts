import { MONTH_SHORT_NAMES, spokenMonth, yearMonthParts } from "@/lib/month";

import type {
  BarsChart,
  CategoryKind,
  ChartCard,
  ChartColumn,
  ChartData,
  ChartNote,
  ChartValue,
  Catalog,
  ColumnsChart,
  SeriesKey,
} from "../api/types";
import { CHART_DEFINITIONS } from "./charts";
import { isKnownChartValue } from "./known-chart";
import { CARD, CHART, EMPTY_CHARTS, NOTES, OFFSETS, SERIES, WORDS } from "./texts";

const SHORT_NAME = 3;
const LEFT_OUT: readonly ChartNote[] = [
  "payroll_hidden",
  "payroll_left_out",
  "grain_and_withheld_left_out",
  "money_dated_ahead",
  "transfers_left_out",
];

export function chartNeedsCatalog({ ready }: ChartCard): boolean {
  return Boolean(ready.options.account_id ?? ready.options.category_id);
}

export function categoryKind({ ready }: ChartCard, catalog: Catalog | undefined): CategoryKind | null {
  if (ready.chart === "income_by_category") return "income";
  if (ready.chart !== "category_by_month") return "expense";
  return catalog?.categories.find((category) => category.id === ready.options.category_id)?.kind ?? null;
}

export function noteTexts(
  notes: readonly ChartNote[],
  card: ChartCard,
  catalog: Catalog | undefined,
  empty = false,
): string[] {
  const kind = categoryKind(card, catalog);
  return notes
    .filter((note) => !empty || LEFT_OUT.includes(note))
    .flatMap((note) => {
      if (note !== "offsets_included") return [NOTES[note]];
      return kind ? [OFFSETS[kind]] : [];
    });
}

export function headerOf({ ready }: ChartCard): string {
  const { axis } = CHART_DEFINITIONS[ready.chart];
  if (axis === "delay") return CHART.delay;
  return ready.chart === "open_by_due_month" ? CHART.due : CHART.month;
}

export function seriesName(key: SeriesKey | null, card: ChartCard, catalog: Catalog | undefined): string {
  if (key === "category") {
    const kind = categoryKind(card, catalog);
    if (kind) return kind === "income" ? CHART.received : CHART.paid;
  }
  return key ? SERIES[key] : "";
}

export function columnName(column: ChartColumn): string {
  if (column.kind === "overdue") return CHART.overdue;
  if (column.kind === "later") return CHART.later;
  if (column.kind === "late") return CHART.delays[column.days ?? "30"];
  const { year, month } = yearMonthParts(column.month ?? "");
  return `${MONTH_SHORT_NAMES[month - 1].toLowerCase()}/${String(year).slice(-2)}`;
}

export function columnShortName(column: ChartColumn): string {
  const name = columnName(column);
  return column.kind === "month" ? name.slice(0, SHORT_NAME) : name;
}

function periodText({ ready }: ChartCard, { period }: BarsChart): string | null {
  const chosen = ready.options.period;
  if (!period || !chosen) return null;
  const month = period.from.slice(0, 7);
  return CHART.period[chosen](chosen === "this_year" ? month.slice(0, 4) : spokenMonth(month));
}

export function chartSubtitle(card: ChartCard, chart: ChartData, catalog: Catalog | undefined): string | null {
  if (chart.shape === "bars") return periodText(card, chart);
  const { months, account_id: accountId } = card.ready.options;
  if (!months) return null;
  const takesAccount = CHART_DEFINITIONS[card.ready.chart].options.includes("account_id");
  const name = catalog?.accounts.find((account) => account.id === accountId)?.name;
  const account = accountId ? name && WORDS.account(name) : WORDS.allAccounts;
  return [takesAccount ? account : null, CHART.months(months)].filter(Boolean).join(" · ");
}

function monthsSentence(title: string, { columns }: ColumnsChart): string {
  const months = columns.flatMap((column) => (column.month ? [spokenMonth(column.month)] : []));
  return CHART.byMonth(title, months[0], months[months.length - 1]);
}

export function chartSentence(card: ChartCard, chart: ChartData): string {
  if (chart.shape === "bars") {
    const period = periodText(card, chart);
    return period ? CHART.byPeriod(card.title, period) : CHART.today(card.title);
  }
  const { axis } = CHART_DEFINITIONS[card.ready.chart];
  if (axis === "due") return CHART.byDue(card.title);
  return axis === "delay" ? CHART.byDelay(card.title) : monthsSentence(card.title, chart);
}

export function spokenChart(card: ChartCard, value: ChartValue): string {
  if (!isKnownChartValue(card, value)) return CARD.unsupported;
  if (value.state === "no_permission") return CARD.noPermission;
  if (value.state === "unavailable") return CARD.recordGone;
  if (value.state !== "ok" || !value.chart) return CARD.failed;
  return value.chart.empty ? EMPTY_CHARTS[card.ready.chart] : chartSentence(card, value.chart);
}
