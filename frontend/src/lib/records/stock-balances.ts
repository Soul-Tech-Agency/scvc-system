import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "./scope";

export type StockBalance = components["schemas"]["StockBalanceData"];
export type StockBalancePage = components["schemas"]["StockBalanceListBody"];
export type StockBalanceListParams = NonNullable<
  operations["inventory_stock_balance_list"]["parameters"]["query"]
>;

export const NEGATIVE_COUNT_PARAMS: StockBalanceListParams = {
  negative: true,
  exclude_closed_harvests: true,
  per_page: 1,
};

export const stockBalanceKeys = {
  all: ["stock-balances"] as const,
  lists: () => [...stockBalanceKeys.all, "list"] as const,
  list: (params: StockBalanceListParams, scope?: RecordScope) =>
    [...stockBalanceKeys.lists(), { ...params, ...scopeKey(scope) }] as const,
};

export async function fetchStockBalances(
  params: StockBalanceListParams,
  { signal, ...scope }: RequestScope = {},
): Promise<StockBalancePage> {
  const result = await api.GET("/stock-balances", {
    params: { query: params, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result);
}

export function stockBalanceListQueryOptions(
  params: StockBalanceListParams,
  scope?: RecordScope,
) {
  return queryOptions({
    queryKey: stockBalanceKeys.list(params, scope),
    queryFn: ({ signal }) => fetchStockBalances(params, { ...scope, signal }),
  });
}
