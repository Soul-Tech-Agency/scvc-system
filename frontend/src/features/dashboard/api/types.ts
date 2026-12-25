import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

/** The formulas this screen reads; a card with another one is not a `Card` (`isKnownCard`). */
export type Formula =
  | Schemas["DashboardMetricFormulaData"]
  | Schemas["DashboardConstantFormulaData"]
  | { op: Schemas["DashboardOperatorData"]; args: Formula[] };
export type Card = Omit<Schemas["DashboardCardData"], "formula"> & { formula: Formula };
export type LayoutCard = Schemas["DashboardLayoutCardData"];
export type LayoutInput = Schemas["DashboardInput"];
export type CardFormat = Card["format"];
export type CardWidth = Card["width"];
export type CardValue = Schemas["DashboardCardValueData"];
export type Catalog = Schemas["DashboardCatalogData"];
export type CatalogMetric = Catalog["metrics"][number];
export type CatalogProduct = Catalog["products"][number];
export type CatalogHarvest = Catalog["harvests"][number];
export type Dashboard = Schemas["DashboardData"];
export type DashboardValues = Schemas["DashboardValuesData"];
export type FigureUnit = Schemas["DashboardUnitData"];
export type MetricLeaf = Extract<Formula, { metric: string }>;
export type MetricParams = NonNullable<MetricLeaf["params"]>;
export type MetricParam = CatalogMetric["params"][number];
export type Season = NonNullable<MetricParams["season"]>;
