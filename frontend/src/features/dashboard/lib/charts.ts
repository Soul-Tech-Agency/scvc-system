import type { ChartCard, ChartId, ChartNote, ChartOptionName, ChartOptions, LayoutCard } from "../api/types";
import { MAX_TITLE } from "./limits";
import { hasOnly, isObject } from "./known-value";
import { CHART_NAMES, MONTHS, PERIODS } from "./texts";
import { cutText } from "./title";

export type ChartDefinition = {
  shape: "columns" | "bars";
  axis: "month" | "due" | "delay" | "period" | "today";
  options: readonly ChartOptionName[];
  rows: number;
  notes: readonly ChartNote[];
};

const DUE_ROWS = 8;
const EXPECTED_ROWS = 7;
const DELAY_ROWS = 4;
const BAR_ROWS = 8;

export const CHART_DEFINITIONS: Record<ChartId, ChartDefinition> = {
  money_in_and_out: { shape: "columns", axis: "month", options: ["months", "account_id"], rows: 0, notes: [] },
  account_balance_by_month: {
    shape: "columns",
    axis: "month",
    options: ["months", "account_id"],
    rows: 0,
    notes: [],
  },
  open_by_due_month: { shape: "columns", axis: "due", options: [], rows: DUE_ROWS, notes: [] },
  expenses_by_category: {
    shape: "bars",
    axis: "period",
    options: ["period"],
    rows: BAR_ROWS,
    notes: ["grain_and_withheld_left_out", "offsets_included"],
  },
  money_left_by_month: {
    shape: "columns",
    axis: "month",
    options: ["months", "account_id"],
    rows: 0,
    notes: ["not_profit"],
  },
  expected_cash: { shape: "columns", axis: "due", options: [], rows: EXPECTED_ROWS, notes: ["expected_cash"] },
  balance_by_account: { shape: "bars", axis: "today", options: [], rows: BAR_ROWS, notes: [] },
  overdue_by_delay: { shape: "columns", axis: "delay", options: [], rows: DELAY_ROWS, notes: [] },
  income_by_category: {
    shape: "bars",
    axis: "period",
    options: ["period"],
    rows: BAR_ROWS,
    notes: ["offsets_included"],
  },
  expenses_by_month: {
    shape: "columns",
    axis: "month",
    options: ["months"],
    rows: 0,
    notes: ["grain_and_withheld_left_out", "offsets_included"],
  },
  category_by_month: {
    shape: "columns",
    axis: "month",
    options: ["months", "category_id"],
    rows: 0,
    notes: ["offsets_included"],
  },
};

export const CHART_IDS = Object.keys(CHART_DEFINITIONS) as ChartId[];

const CARD_FIELDS = ["id", "kind", "title", "width", "ready"];
const REQUIRED: readonly ChartOptionName[] = ["months", "period", "category_id"];
const CHART_WIDTHS: readonly unknown[] = [2, 3];

export function isChartId(id: unknown): id is ChartId {
  return typeof id === "string" && Object.hasOwn(CHART_DEFINITIONS, id);
}

function isKnownOption(name: ChartOptionName, value: unknown): boolean {
  if (name === "months") return MONTHS.some((option) => option.value === String(value));
  if (name === "period") return PERIODS.some((option) => option.value === value);
  return typeof value === "string";
}

function areKnownOptions(id: ChartId, options: unknown): boolean {
  if (!isObject(options)) return false;
  const { options: taken } = CHART_DEFINITIONS[id];
  return (
    hasOnly(options, taken) &&
    taken.every((name) =>
      options[name] === undefined ? !REQUIRED.includes(name) : isKnownOption(name, options[name]),
    )
  );
}

export function isChartCard(card: LayoutCard): card is ChartCard {
  const fields: Record<string, unknown> = card;
  const { ready } = fields;
  return (
    hasOnly(fields, CARD_FIELDS) &&
    fields.kind === "chart" &&
    typeof fields.title === "string" &&
    CHART_WIDTHS.includes(fields.width) &&
    isObject(ready) &&
    hasOnly(ready, ["chart", "options"]) &&
    isChartId(ready.chart) &&
    areKnownOptions(ready.chart, ready.options)
  );
}

export function rowsOf({ chart, options }: ChartCard["ready"]): number {
  return CHART_DEFINITIONS[chart].rows || (options.months ?? 0);
}

export function defaultOptions(id: ChartId): ChartOptions {
  const { options } = CHART_DEFINITIONS[id];
  return {
    ...(options.includes("months") ? { months: 6 } : {}),
    ...(options.includes("period") ? { period: "this_month" } : {}),
  };
}

export function suggestedChartTitle(
  id: ChartId,
  names: { account?: string; category?: string } = {},
): string {
  const { account, category } = names;
  if (id === "category_by_month") return category ? cutText(`${category} por mês`, MAX_TITLE) : "";
  return cutText([CHART_NAMES[id], account].filter(Boolean).join(" · "), MAX_TITLE);
}
