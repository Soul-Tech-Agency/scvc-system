import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { dataOf } from "@/lib/api/client";

import { payrollApi } from "./client";
import { runKeys } from "./keys";
import type { RunListBody, RunListQuery, RunSummaryData } from "./types";

export type RunSummary = RunSummaryData;

export async function fetchRuns(query: RunListQuery, signal?: AbortSignal): Promise<RunListBody> {
  return dataOf(await payrollApi.GET("/payroll/runs", { params: { query }, signal }));
}

export function useRuns(query: RunListQuery) {
  return useQuery({
    queryKey: runKeys.list(query),
    queryFn: ({ signal }) => fetchRuns(query, signal),
    placeholderData: keepPreviousData,
  });
}
