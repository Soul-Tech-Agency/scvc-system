import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";

import { accountKeys } from "@/lib/account/keys";
import type { CompanyExport } from "@/lib/account/queries";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { LONG_JOB_WINDOW, useWaitWindow } from "@/lib/wait-window";

export type { CompanyExport };
export type CompanyExportStatus = CompanyExport["status"];
export type CompanyExportsPage = components["schemas"]["CompanyExportListBody"];

export const COMPANY_EXPORTS_PAGE_SIZE = 100;

export const companyExportKeys = {
  all: () => accountKeys.companyExports(),
  page: (page: number) => [...accountKeys.companyExports(), "list", page] as const,
};

export function isBuilding(body: CompanyExportsPage): boolean {
  return body.data.some((item) => item.status === "building" && !item.refusal);
}

function hasActiveExport(body: CompanyExportsPage): boolean {
  return body.data.some((item) => item.status === "building" || item.status === "ready");
}

export function canDownload(item: CompanyExport, now: number): boolean {
  if (item.status !== "ready" || !item.expires_at) return false;
  return Date.parse(item.expires_at) > now;
}

export function companyExportDownloadPath(id: string): string {
  return `/company-exports/${encodeURIComponent(id)}/download`;
}

export async function fetchCompanyExports(
  page: number,
  signal?: AbortSignal,
): Promise<CompanyExportsPage> {
  const result = await api.GET("/company-exports", {
    params: { query: { page, per_page: COMPANY_EXPORTS_PAGE_SIZE } },
    signal,
  });
  return dataOf(result);
}

export function useCompanyExports(page = 1) {
  const queryClient = useQueryClient();
  const wait = useWaitWindow(LONG_JOB_WINDOW);
  const query = useQuery({
    queryKey: companyExportKeys.page(page),
    queryFn: async ({ signal }) => {
      const body = await fetchCompanyExports(page, signal);
      if (page === 1) {
        queryClient.setQueryData(accountKeys.companyExportsPresence(), hasActiveExport(body));
      } else {
        void queryClient.invalidateQueries({
          queryKey: accountKeys.companyExportsPresence(),
          exact: true,
        });
      }
      return body;
    },
    placeholderData: keepPreviousData,
    refetchInterval: wait.refetchWhile(isBuilding),
    refetchIntervalInBackground: false,
  });
  return { query, timedOut: wait.timedOut };
}
