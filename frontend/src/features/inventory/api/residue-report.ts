import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

export type ResidueReportData = components["schemas"]["ResidueReportData"];
export type ResidueReportProduct = components["schemas"]["ResidueReportProductData"];
export type ResidueReportParams = operations["inventory_residue_report_get"]["parameters"]["query"];

export const residueReportKeys = {
  all: ["residue-report"] as const,
  period: (params: ResidueReportParams) => ["residue-report", params] as const,
};

async function fetchResidueReport(params: ResidueReportParams, signal?: AbortSignal): Promise<ResidueReportData> {
  return dataOf(await api.GET("/residue-report", { params: { query: params }, signal })).data;
}

export function useResidueReport(params: ResidueReportParams) {
  return useQuery({
    queryKey: residueReportKeys.period(params),
    queryFn: ({ signal }) => fetchResidueReport(params, signal),
    placeholderData: keepPreviousData,
    staleTime: 0,
  });
}
