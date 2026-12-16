import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type ExpenseReport = components["schemas"]["ExpenseReportData"];
export type ExpenseAmounts = components["schemas"]["ExpenseAmountsData"];
export type ExpenseCategoryLine = components["schemas"]["ExpenseCategoryData"];
export type ExpenseOutsideAmounts = components["schemas"]["ExpenseOutsideLineData"];
export type ExpenseSuppliers = components["schemas"]["ExpenseSuppliersData"];
export type ExpenseRange = components["schemas"]["ExpenseRangeData"];

export type ExpenseReportParams = { from: string; to: string };

export const expenseReportKeys = {
  all: ["expense-report"] as const,
  report: (params: ExpenseReportParams) => [...expenseReportKeys.all, params] as const,
};

export async function fetchExpenseReport(params: ExpenseReportParams, signal?: AbortSignal): Promise<ExpenseReport> {
  return dataOf(await api.GET("/finance/reports/expenses", { params: { query: params }, signal })).data;
}

export function expenseReportQueryOptions(params: ExpenseReportParams) {
  return queryOptions({
    queryKey: expenseReportKeys.report(params),
    queryFn: ({ signal }) => fetchExpenseReport(params, signal),
  });
}

export function useExpenseReport(params: ExpenseReportParams | null) {
  return useQuery({
    ...expenseReportQueryOptions(params ?? { from: "", to: "" }),
    placeholderData: keepPreviousData,
    enabled: params !== null,
  });
}

export type ForgivenAmounts = { forgiven: number; previous_forgiven: number; year_before_forgiven: number };

export type ForgivenCategoryLine = ForgivenAmounts & {
  category_id: string;
  category_name: string;
  removed: boolean;
};

export type ExpenseForgiven = {
  total: ForgivenAmounts;
  categories: ForgivenCategoryLine[];
  personnel: ForgivenAmounts | null;
  outside: { grain_purchase: ForgivenAmounts | null; withheld_taxes: ForgivenAmounts | null };
};

export type ExpenseReportForgivenFields = { forgiven?: ExpenseForgiven | null };

export function forgivenOf(report: Pick<ExpenseReport, "period"> & ExpenseReportForgivenFields): ExpenseForgiven | null {
  return report.forgiven ?? null;
}
