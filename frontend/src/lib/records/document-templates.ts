import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type DocumentTemplateSummary = components["schemas"]["TemplateSummaryData"];
export type DocumentDataSource = components["schemas"]["DataSourceData"];

export const documentTemplateKeys = {
  all: ["printable-forms"] as const,
  usable: (dataSource: DocumentDataSource) => [...documentTemplateKeys.all, "templates", "list", { kind: "document", data_source: dataSource, usable: true }] as const,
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
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
}

export function documentIssuePath(templateId: string, contractId?: string): string {
  const base = `/formularios/modelos/${encodeURIComponent(templateId)}/emitir`;
  return contractId ? `${base}?contrato=${encodeURIComponent(contractId)}` : base;
}
