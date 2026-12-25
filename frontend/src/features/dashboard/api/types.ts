import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Formula = Schemas["DashboardFormulaData"];
export type FunctionFormula = Schemas["DashboardFunctionFormulaData"];
export type FunctionName = Schemas["DashboardFunctionData"];
export type Comparison = Schemas["DashboardComparisonData"];
export type Comparator = Schemas["DashboardComparatorData"];
export type PlainFormula =
  | Schemas["DashboardMetricFormulaData"]
  | Schemas["DashboardConstantFormulaData"]
  | { op: Schemas["DashboardOperatorData"]; args: PlainFormula[] };
export type Card = Schemas["DashboardCardData"];
export type PlainCard = Omit<Card, "formula"> & { formula: PlainFormula };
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
export type CardLeaf = Extract<Formula, { card: string }>;
export type FigureLeaf = MetricLeaf | CardLeaf;
export type MetricParams = NonNullable<MetricLeaf["params"]>;
export type MetricParam = CatalogMetric["params"][number];
export type Season = NonNullable<MetricParams["season"]>;
