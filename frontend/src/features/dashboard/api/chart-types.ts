import type { components } from "@/lib/api/schema";

import type { CardFormat, FigureUnit } from "./types";

type Schemas = components["schemas"];

export type ChartId = Schemas["DashboardChartIdData"];
export type BarsChartId = Extract<
  ChartId,
  | "expenses_by_category"
  | "income_by_category"
  | "balance_by_account"
  | "paid_by_supplier"
  | "receivable_by_client"
  | "payable_by_supplier"
  | "payable_by_category"
  | "stock_by_product"
  | "stock_by_harvest"
  | "stock_at_board_price"
  | "purchases_by_producer"
  | "sales_by_buyer"
  | "field_cost_per_hectare"
  | "field_yield_per_hectare"
>;
export type ColumnsChartId = Exclude<ChartId, BarsChartId>;
export type ChartCard = Schemas["DashboardChartCardData"];
export type ReadyChart = ChartCard["ready"];
export type ChartPeriod = Schemas["DashboardChartPeriodData"];
export type ChartColumn = Schemas["DashboardChartColumnData"];
export type ChartPoint = Schemas["DashboardChartPointData"];
export type SeriesKey = Schemas["DashboardChartSeriesKeyData"];
export type ChartSeries = Schemas["DashboardChartSeriesData"];
export type ChartNote = Schemas["DashboardChartNoteData"];
export type ColumnsChart = Schemas["DashboardColumnsChartData"];
export type BarName = Schemas["DashboardChartNameData"];
export type BarNameCode = Schemas["DashboardChartNameCodeData"];
export type BarsChart = Schemas["DashboardBarsChartData"];
export type ChartData = Schemas["DashboardChartData"];
export type ChartChosen = ChartData["chosen"];
export type ChartValue = Schemas["DashboardChartValueData"];
export type ChartAnswer = Schemas["DashboardChartValueBody"];
export type NumberHistory = Omit<ChartValue, "chart"> & { chart: ColumnsChart | null };
export type CategoryKind = Schemas["DashboardCategoryKindData"];
export type FigureStyle = { unit: FigureUnit | null; format: CardFormat; productUnit?: string | null };
export type ChartNames = { account?: string | null; categoryKind?: CategoryKind; figure?: FigureStyle };
