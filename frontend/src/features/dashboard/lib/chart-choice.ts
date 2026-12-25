import type { ChartCard, ChartId, ChartPeriod, ReadyChart } from "../api/chart-types";
import type { Catalog } from "../api/types";
import { CHART_DEFINITIONS, isKnownChart } from "./chart-model";
import { MAX_TITLE } from "./limits";
import { BUILDER, CHART_FIELDS, CHART_TITLES } from "./texts";
import { cutText } from "./title";
import type { Readable } from "./validation";

export type ChartChoice = {
  chart: ChartId | null;
  months: "6" | "12";
  period: ChartPeriod;
  accountId: string | null;
  categoryId: string | null;
};

export type ReadableChoices = Readable & { categories: boolean };

export const NEW_CHOICE: ChartChoice = {
  chart: null,
  months: "6",
  period: "this_month",
  accountId: null,
  categoryId: null,
};

export function availableCharts(catalog: Catalog): ChartId[] {
  return catalog.charts.map(({ id }) => id).filter(isKnownChart);
}

export function choiceFields(chart: ChartId) {
  const definition = CHART_DEFINITIONS[chart];
  const isColumns = definition.shape === "columns";
  return {
    months: isColumns && definition.columns === null,
    period: !isColumns && definition.hasPeriod,
    account: isColumns && definition.takesAccount === true,
    category: chart === "category_by_month",
  };
}

export function goneChoices(
  { chart, accountId, categoryId }: ChartChoice,
  { accounts, categories }: Catalog,
  readable: ReadableChoices,
): Partial<Record<keyof ChartChoice, string>> {
  if (!chart) return {};
  const takes = choiceFields(chart);
  const isGone = (id: string | null, options: readonly { id: string }[]) =>
    id !== null && !options.some((option) => option.id === id);
  return {
    ...(takes.account && readable.accounts && isGone(accountId, accounts) ? { accountId: BUILDER.accountGone } : {}),
    ...(takes.category && readable.categories && isGone(categoryId, categories)
      ? { categoryId: CHART_FIELDS.categoryGone }
      : {}),
  };
}

export function choiceToReady({ chart, months, period, accountId, categoryId }: ChartChoice): ReadyChart | null {
  if (!chart) return null;
  const takes = choiceFields(chart);
  if (takes.category && !categoryId) return null;
  return {
    chart,
    options: {
      ...(takes.months ? { months: months === "12" ? 12 : 6 } : {}),
      ...(takes.period ? { period } : {}),
      ...(takes.account && accountId ? { account_id: accountId } : {}),
      ...(takes.category && categoryId ? { category_id: categoryId } : {}),
    },
  };
}

export function readyToChoice({ ready: { chart, options } }: ChartCard): ChartChoice {
  return {
    chart,
    months: options.months === 12 ? "12" : "6",
    period: options.period ?? NEW_CHOICE.period,
    accountId: options.account_id ?? null,
    categoryId: options.category_id ?? null,
  };
}

export function suggestedChartTitle({ chart, accountId, categoryId }: ChartChoice, catalog: Catalog): string {
  if (!chart) return "";
  const takes = choiceFields(chart);
  const category = takes.category && catalog.categories.find(({ id }) => id === categoryId)?.name;
  if (category) return cutText(CHART_FIELDS.ofCategory(category), MAX_TITLE);
  const account = takes.account && catalog.accounts.find(({ id }) => id === accountId)?.name;
  return cutText([CHART_TITLES[chart], account].filter(Boolean).join(" · "), MAX_TITLE);
}
