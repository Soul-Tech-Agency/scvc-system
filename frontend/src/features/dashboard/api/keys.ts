import type { CardFormat, ChartCard, Formula } from "./types";

export type CompanyId = string | undefined;

export const dashboardKeys = {
  all: ["dashboard"] as const,
  company: (companyId: CompanyId) => [...dashboardKeys.all, companyId ?? null] as const,
  layout: (companyId: CompanyId) => [...dashboardKeys.company(companyId), "layout"] as const,
  values: (companyId: CompanyId) => [...dashboardKeys.company(companyId), "values"] as const,
  catalog: (companyId: CompanyId) => [...dashboardKeys.company(companyId), "catalog"] as const,
  chart: (companyId: CompanyId, { id, ready }: Pick<ChartCard, "id" | "ready">) =>
    [...dashboardKeys.company(companyId), "chart", id, ready] as const,
  chartPreview: (companyId: CompanyId, ready: ChartCard["ready"] | null) =>
    [...dashboardKeys.company(companyId), "chart-preview", ready] as const,
  preview: (companyId: CompanyId, formula: Formula | null, format: CardFormat) =>
    [...dashboardKeys.company(companyId), "preview", formula, format] as const,
};
