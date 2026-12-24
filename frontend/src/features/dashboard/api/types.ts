import type { components } from "./schema";

type Schemas = components["schemas"];

export type Card = Schemas["Card"];
export type CardFormat = Card["format"];
export type CardWidth = Card["width"];
export type CardValue = Schemas["CardValue"];
export type Catalog = Schemas["CatalogData"]["data"];
export type CatalogMetric = Catalog["metrics"][number];
export type CatalogProduct = Catalog["products"][number];
export type CatalogHarvest = Catalog["harvests"][number];
export type Dashboard = Schemas["DashboardData"]["data"];
export type DashboardValues = Schemas["ValuesData"]["data"];
export type Formula = Schemas["Formula"];
export type FigureUnit = Schemas["Unit"];
export type MetricLeaf = Extract<Formula, { metric: string }>;
export type MetricParams = NonNullable<MetricLeaf["params"]>;
export type MetricParam = CatalogMetric["params"][number];
export type Season = NonNullable<MetricParams["season"]>;
