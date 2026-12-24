import { z } from "zod";

import type { Catalog, ChartCard, ChartId, ChartPeriod } from "../api/types";
import { CHART_DEFINITIONS, defaultOptions, suggestedChartTitle } from "./charts";
import { titleSchema } from "./form-values";
import { BUILDER, CHART_EDITOR } from "./texts";

export const ALL_ACCOUNTS = "all";

export type ChartForm = {
  title: string;
  width: "2" | "3";
  months: "6" | "12";
  period: ChartPeriod;
  accountId: string;
  categoryId: string;
};

type Readable = { accounts: boolean; categories: boolean };

export function readyToForm(title: string, width: number, { options }: ChartCard["ready"]): ChartForm {
  return {
    title,
    width: width === 3 ? "3" : "2",
    months: options.months === 12 ? "12" : "6",
    period: options.period ?? "this_month",
    accountId: options.account_id ?? ALL_ACCOUNTS,
    categoryId: options.category_id ?? "",
  };
}

export function newChartForm(chart: ChartId): ChartForm {
  return readyToForm(suggestedChartTitle(chart), 2, { chart, options: defaultOptions(chart) });
}

export function formToReady(chart: ChartId, form: Omit<ChartForm, "title" | "width">): ChartCard["ready"] {
  const { options } = CHART_DEFINITIONS[chart];
  return {
    chart,
    options: {
      ...(options.includes("months") ? { months: Number(form.months) } : {}),
      ...(options.includes("period") ? { period: form.period } : {}),
      ...(options.includes("account_id") && form.accountId !== ALL_ACCOUNTS
        ? { account_id: form.accountId }
        : {}),
      ...(options.includes("category_id") ? { category_id: form.categoryId } : {}),
    },
  };
}

export function formToChart(id: string, chart: ChartId, form: ChartForm): ChartCard {
  return {
    id,
    kind: "chart",
    title: form.title.trim(),
    width: Number(form.width),
    ready: formToReady(chart, form),
  };
}

export function titleOf(chart: ChartId, form: Pick<ChartForm, "accountId" | "categoryId">, catalog: Catalog): string {
  return suggestedChartTitle(chart, {
    account: catalog.accounts.find((account) => account.id === form.accountId)?.name,
    category: catalog.categories.find((category) => category.id === form.categoryId)?.name,
  });
}

export function accountError(accountId: string, catalog: Catalog, readable: Readable): string | null {
  if (accountId === ALL_ACCOUNTS || !readable.accounts) return null;
  return catalog.accounts.some((account) => account.id === accountId) ? null : BUILDER.accountGone;
}

export function categoryError(
  chart: ChartId,
  categoryId: string,
  catalog: Catalog,
  readable: Readable,
): string | null {
  if (!CHART_DEFINITIONS[chart].options.includes("category_id")) return null;
  if (categoryId === "") return CHART_EDITOR.chooseCategory;
  if (!readable.categories) return null;
  return catalog.categories.some((category) => category.id === categoryId) ? null : CHART_EDITOR.categoryGone;
}

export function chartFormSchema(chart: ChartId, catalog: Catalog, readable: Readable) {
  const refuse = (context: z.RefinementCtx, message: string | null) => {
    if (message) context.addIssue({ code: "custom", message });
  };
  return z.object({
    title: titleSchema,
    width: z.enum(["2", "3"]),
    months: z.enum(["6", "12"]),
    period: z.enum(["this_month", "last_month", "this_year"]),
    accountId: z
      .string()
      .superRefine((accountId, context) => refuse(context, accountError(accountId, catalog, readable))),
    categoryId: z
      .string()
      .superRefine((categoryId, context) =>
        refuse(context, categoryError(chart, categoryId, catalog, readable)),
      ),
  });
}
