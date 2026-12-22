import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type DocumentTemplateSummary = components["schemas"]["TemplateSummaryData"];
export type DocumentDataSource = components["schemas"]["DataSourceData"];

export const USABLE_TEMPLATES_STALE_TIME = 5 * 60_000;

export const documentTemplateKeys = {
  all: ["printable-forms"] as const,
  usable: (dataSource: DocumentDataSource) => [...documentTemplateKeys.all, "templates", "usable-documents", dataSource] as const,
};

export async function fetchUsableDocumentTemplates(dataSource: DocumentDataSource, signal?: AbortSignal): Promise<DocumentTemplateSummary[]> {
  const body = dataOf(
    await api.GET("/printable-forms/templates", {
      params: { query: { kind: "document", data_source: dataSource, usable: true } },
      signal,
    }),
  );
  return body.data;
}

export function usableDocumentTemplatesQueryOptions(dataSource: DocumentDataSource) {
  return queryOptions({
    queryKey: documentTemplateKeys.usable(dataSource),
    queryFn: ({ signal }) => fetchUsableDocumentTemplates(dataSource, signal),
    staleTime: USABLE_TEMPLATES_STALE_TIME,
    retry: false,
  });
}

export function documentIssuePath(templateId: string, contractId?: string): string {
  const base = `/formularios/modelos/${encodeURIComponent(templateId)}/emitir`;
  return contractId ? `${base}?contrato=${encodeURIComponent(contractId)}` : base;
}
