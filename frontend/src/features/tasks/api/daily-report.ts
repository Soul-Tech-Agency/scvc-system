import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { todayInBrasilia } from "@/lib/period";

import { dailyReportKeys } from "./keys";
import { toDailyReport, type DailyReport } from "./wire";

export type { DailyReport } from "./wire";

export async function fetchDailyReport(date: string, signal?: AbortSignal): Promise<DailyReport> {
  return toDailyReport(dataOf(await api.GET("/daily-reports/{date}", { params: { path: { date } }, signal })).data);
}

export function useDailyReport(date: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: dailyReportKeys.detail(date),
    queryFn: ({ signal }) => fetchDailyReport(date, signal),
    enabled,
    staleTime: 0,
    placeholderData: date === todayInBrasilia() ? undefined : keepPreviousData,
  });
}
