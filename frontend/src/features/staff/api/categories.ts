import { queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { salaryKeys } from "./keys";

export async function fetchExpenseCategories(signal?: AbortSignal) {
  return dataOf(await api.GET("/categories", { params: { query: { kind: "expense", per_page: 100 } }, signal })).data;
}

export function expenseCategoriesOptions() {
  return queryOptions({ queryKey: salaryKeys.categories(), queryFn: ({ signal }) => fetchExpenseCategories(signal) });
}

export function useExpenseCategories({ enabled }: { enabled: boolean }) {
  return useQuery({ ...expenseCategoriesOptions(), enabled });
}
