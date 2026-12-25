import { MONTH_SHORT_NAMES, spokenMonth, yearMonthParts } from "@/lib/month";

import type {
  CategoryKind,
  ChartCard,
  ChartColumn,
  ChartNames,
  ChartNote,
  ChartPoint,
  ColumnsChart,
  SeriesKey,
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
  return ready.chart === "category_by_month" ? names.categoryKind : "expense";
}

export function noteTexts({ notes, empty }: ColumnsChart, card: ChartCard, names: ChartNames): string[] {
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

export function seriesName(key: SeriesKey, names: ChartNames): string {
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
  return reason === "too_large" ? CARD.tooLarge : CHART.noAccount;
}

export function accountName({ options }: ChartCard["ready"], { account }: ChartNames): string | null {
  if (!options.account_id || account === undefined) return null;
  return WORDS.account(account ?? CHART.hiddenName);
}

export function chartSubtitle({ ready }: ChartCard, names: ChartNames): string | null {
  const { months, account_id: accountId } = ready.options;
  if (!months) return null;
  const account = accountId ? accountName(ready, names) : WORDS.allAccounts;
  return [CHART_DEFINITIONS[ready.chart].takesAccount ? account : null, CHART.months(months)]
    .filter(Boolean)
    .join(" · ");
}

export function chartSentence({ title, ready }: ChartCard, { columns }: ColumnsChart): string {
  const { axis } = CHART_DEFINITIONS[ready.chart];
  if (axis === "due") return CHART.byDue(title);
  if (axis === "delay") return CHART.byDelay(title);
  const months = columns.flatMap((column) => (column.month ? [spokenMonth(column.month)] : []));
  return CHART.byMonth(title, months[0], months[months.length - 1]);
}
