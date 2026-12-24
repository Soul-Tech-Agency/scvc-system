import type { CardFormat, Formula } from "./types";

export const dashboardKeys = {
  all: ["dashboard"] as const,
  layout: () => [...dashboardKeys.all, "layout"] as const,
  values: () => [...dashboardKeys.all, "values"] as const,
  catalog: () => [...dashboardKeys.all, "catalog"] as const,
  preview: (formula: Formula | null, format: CardFormat) =>
    [...dashboardKeys.all, "preview", formula, format] as const,
};
