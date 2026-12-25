import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type ChartId = Schemas["DashboardChartIdData"];
export type BarsChartId = Extract<ChartId, "expenses_by_category" | "income_by_category" | "balance_by_account">;
export type ColumnsChartId = Exclude<ChartId, BarsChartId>;
export type ChartCard = Schemas["DashboardChartCardData"];
export type ChartCardInput = Schemas["DashboardChartCardInput"];
export type ChartColumn = Schemas["DashboardChartColumnData"];
export type ChartPoint = Schemas["DashboardChartPointData"];
export type SeriesKey = Schemas["DashboardChartSeriesKeyData"] | "value";
export type ChartSeries = Omit<Schemas["DashboardChartSeriesData"], "key"> & { key: SeriesKey | null };
export type ChartNote = Schemas["DashboardChartNoteData"];
export type ColumnsChart = Omit<Schemas["DashboardColumnsChartData"], "series"> & { series: ChartSeries[] };
export type BarName = Schemas["DashboardChartNameData"];
export type BarNameCode = Schemas["DashboardChartNameCodeData"];
export type BarsChart = Schemas["DashboardBarsChartData"];
export type ChartData = ColumnsChart | BarsChart;
export type ChartValue = Schemas["DashboardCardValueData"] & { chart: ChartData | null };
export type ChartAnswer = Schemas["DashboardChartValueBody"];
export type PastComparison = { month: string; value: string; difference: string };
export type NumberHistory = Schemas["DashboardCardValueData"] & {
  chart: ColumnsChart | null;
  comparison: PastComparison | null;
};
export type CategoryKind = Schemas["DashboardCategoryOptionData"]["kind"];
export type ChartNames = { account?: string | null; categoryKind?: CategoryKind };
