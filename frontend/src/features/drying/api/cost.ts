import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { costKeys, type CostReportParams } from "./keys";

export type CostItem = components["schemas"]["CostItemData"];
export type CostItemInput = components["schemas"]["CostItemInput"];
export type CostReport = components["schemas"]["CostReportData"];
export type ExpenseCategory = components["schemas"]["CategoryData"];

export const MAX_COST_ITEMS = 50;
export const CATEGORIES_PAGE_SIZE = 100;

export async function fetchCostItems(signal?: AbortSignal): Promise<CostItem[]> {
  return dataOf(await api.GET("/drying/cost-items", { signal })).data.items;
}

export async function updateCostItems(items: CostItemInput[]): Promise<CostItem[]> {
  return dataOf(await api.PUT("/drying/cost-items", { body: { items } })).data.items;
}

export async function fetchCostReport(params: CostReportParams, signal?: AbortSignal): Promise<CostReport> {
  return dataOf(await api.GET("/drying/reports/cost", { params: { query: params }, signal })).data;
}

export async function fetchExpenseCategories(signal?: AbortSignal): Promise<ExpenseCategory[]> {
  const categories: ExpenseCategory[] = [];
  for (let page = 1; ; page += 1) {
    const body = dataOf(
      await api.GET("/categories", {
        params: { query: { kind: "expense", page, per_page: CATEGORIES_PAGE_SIZE } },
        signal,
      }),
    );
    categories.push(...body.data);
    if (body.data.length === 0 || page * CATEGORIES_PAGE_SIZE >= body.meta.total) return categories;
  }
}

export function useCostItems() {
  return useQuery({ queryKey: costKeys.items(), queryFn: ({ signal }) => fetchCostItems(signal) });
}

export function useCostReport(params: CostReportParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: costKeys.report(params),
    queryFn: ({ signal }) => fetchCostReport(params, signal),
    enabled,
  });
}

export function useExpenseCategories({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: [...costKeys.all, "categories"] as const,
    queryFn: ({ signal }) => fetchExpenseCategories(signal),
    enabled,
  });
}

export function useUpdateCostItems() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: updateCostItems,
    onSuccess: (items) => {
      queryClient.setQueryData(costKeys.items(), items);
      return queryClient.invalidateQueries({ queryKey: costKeys.reports() });
    },
  });
}
