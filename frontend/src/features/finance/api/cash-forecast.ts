import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { FINANCE_SCOPE } from "./keys";

export type CashForecast = components["schemas"]["CashForecastData"];
export type CashForecastLine = components["schemas"]["ForecastLineData"];
export type CashForecastParams = operations["finance_cash_forecast"]["parameters"]["query"];

export const cashForecastKeys = {
  all: [FINANCE_SCOPE, "cash-forecast"] as const,
  range: (params: CashForecastParams) => [FINANCE_SCOPE, "cash-forecast", params] as const,
};

async function fetchCashForecast(params: CashForecastParams, signal?: AbortSignal): Promise<CashForecast> {
  return dataOf(await api.GET("/finance/cash-forecast", { params: { query: params }, signal })).data;
}

export function useCashForecast(params: CashForecastParams) {
  return useQuery({
    queryKey: cashForecastKeys.range(params),
    queryFn: ({ signal }) => fetchCashForecast(params, signal),
    placeholderData: keepPreviousData,
    staleTime: 0,
  });
}
