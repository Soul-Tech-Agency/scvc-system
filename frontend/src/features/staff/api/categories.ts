import { queryOptions, useQuery } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, companyHeaders, dataOf } from "@/lib/api/client";

import { salaryKeys } from "./keys";

export async function fetchExpenseCategories(companyId?: string, signal?: AbortSignal) {
  return dataOf(
    await api.GET("/categories", {
      params: { query: { kind: "expense", per_page: 100 } },
      headers: companyHeaders(companyId),
      signal,
    }),
  ).data;
}

export function expenseCategoriesOptions(companyId?: string) {
  return queryOptions({
    queryKey: salaryKeys.categories(),
    queryFn: ({ signal }) => fetchExpenseCategories(companyId, signal),
  });
}

export function useExpenseCategories({ enabled }: { enabled: boolean }) {
  const companyId = useActiveCompany()?.company.id;
  return useQuery({ ...expenseCategoriesOptions(companyId), enabled });
}
