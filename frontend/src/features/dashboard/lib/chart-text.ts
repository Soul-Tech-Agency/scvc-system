import { MONTH_SHORT_NAMES, spokenMonth, yearMonthParts } from "@/lib/month";

import type {
  BarName,
  BarsChart,
  CategoryKind,
  ChartCard,
  ChartColumn,
  ChartData,
  ChartNames,
  ChartNote,
  ChartPoint,
  ChartSeries,
} from "../api/chart-types";
import { CHART_DEFINITIONS } from "./chart-model";
import { CARD, CHART, CHART_NOTES, OFFSETS, SERIES, WORDS } from "./texts";

const SHORT_NAME = 3;
const LEFT_OUT: readonly ChartNote[] = [
  "payroll_hidden",
  "payroll_left_out",
  "grain_and_withheld_left_out",
  "money_dated_ahead",
  "transfers_left_out",
];

function categoryKind({ ready }: ChartCard, names: ChartNames): CategoryKind | undefined {
  if (ready.chart === "category_by_month") return names.categoryKind;
  return ready.chart === "income_by_category" ? "income" : "expense";
}

export function noteTexts({ notes, empty }: Pick<ChartData, "notes" | "empty">, card: ChartCard, names: ChartNames): string[] {
  const kind = categoryKind(card, names);
  return notes
    .filter((note) => !empty || LEFT_OUT.includes(note))
    .flatMap((note) => {
      if (note !== "offsets_included") return [CHART_NOTES[note]];
      return [OFFSETS[kind ?? "unknown"]];
    });
}

export function headerOf({ ready }: ChartCard): string {
  if (ready.chart === "overdue_by_delay") return CHART.delay;
  return ready.chart === "open_by_due_month" ? CHART.due : CHART.month;
}

export function seriesName({ key, label }: Pick<ChartSeries, "key" | "label">, names: ChartNames): string {
  if (key === null) return label ?? "";
  if (key !== "category" || !names.categoryKind) return SERIES[key];
  return names.categoryKind === "income" ? CHART.received : CHART.paid;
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

export function missingText({ reason }: ChartPoint): string {
  if (reason === "division_by_zero") return CARD.divisionByZero;
  return reason === "too_large" ? CARD.tooLarge : CHART.noAccount;
}

export function periodText({ ready }: ChartCard, { period }: BarsChart): string | null {
  const chosen = ready.options.period;
  if (!period || !chosen) return null;
  const month = period.from.slice(0, 7);
  return CHART.period[chosen](chosen === "this_year" ? month.slice(0, 4) : spokenMonth(month));
}

export function barName(name: BarName, { ready }: ChartCard): string {
  if ("text" in name) return name.text;
  if (name.code !== "no_partner") return CHART.names[name.code];
  return ready.chart === "receivable_by_client" ? CHART.names.no_client : CHART.names.no_supplier;
}

export function restName(count: number, { ready }: ChartCard): string {
  const definition = CHART_DEFINITIONS[ready.chart];
  return CHART.rest[definition.shape === "bars" ? definition.names : "categories"](count);
}

export function accountName({ options }: ChartCard["ready"], { account }: ChartNames): string | null {
  if (!options.account_id || account === undefined) return null;
  return WORDS.account(account ?? CHART.hiddenName);
}

export function chartSubtitle({ ready }: ChartCard, names: ChartNames): string | null {
  const { months, account_id: accountId } = ready.options;
  if (!months) return null;
  const definition = CHART_DEFINITIONS[ready.chart];
  const takesAccount = definition.shape === "columns" && definition.takesAccount;
  const account = accountId ? accountName(ready, names) : WORDS.allAccounts;
  return [takesAccount ? account : null, CHART.months(months)]
    .filter(Boolean)
    .join(" · ");
}

export function chartSentence(card: ChartCard, chart: ChartData): string {
  const { title, ready } = card;
  if (chart.shape === "bars") return CHART.byName(title, periodText(card, chart) ?? CHART.today);
  if (ready.chart === "overdue_by_delay") return CHART.byDelay(title);
  if (!ready.options.months) return CHART.byDue(title);
  const months = chart.columns.flatMap((column) => (column.month ? [spokenMonth(column.month)] : []));
  return CHART.byMonth(title, months[0], months[months.length - 1]);
}
