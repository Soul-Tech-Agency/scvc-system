import type { ReadyChart } from "./chart-types";
import type { Card, CardFormat, Formula } from "./types";

export type CompanyId = string | undefined;

export const dashboardKeys = {
  all: ["dashboard"] as const,
  company: (companyId: CompanyId) => [...dashboardKeys.all, companyId ?? null] as const,
  layout: (companyId: CompanyId) => [...dashboardKeys.company(companyId), "layout"] as const,
  values: (companyId: CompanyId) => [...dashboardKeys.company(companyId), "values"] as const,
  catalog: (companyId: CompanyId) => [...dashboardKeys.company(companyId), "catalog"] as const,
  ready: (companyId: CompanyId, version: number | null) =>
    [...dashboardKeys.company(companyId), "ready", version] as const,
  preview: (companyId: CompanyId, formula: Formula | null, format: CardFormat, uses: readonly Card[] = []) =>
    [...dashboardKeys.company(companyId), "preview", formula, format, uses] as const,
  chart: (companyId: CompanyId, cardId: string, content: unknown) =>
    [...dashboardKeys.company(companyId), "chart", cardId, content] as const,
  chartPreview: (companyId: CompanyId, ready: ReadyChart | null) =>
    [...dashboardKeys.company(companyId), "chart-preview", ready] as const,
};
