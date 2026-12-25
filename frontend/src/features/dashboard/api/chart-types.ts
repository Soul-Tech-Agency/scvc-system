import type { Place } from "../lib/grid/geometry";
import type { CardValue } from "./types";

export type ColumnsChartId =
  | "money_in_and_out"
  | "account_balance_by_month"
  | "open_by_due_month"
  | "money_left_by_month"
  | "expected_cash"
  | "overdue_by_delay"
  | "expenses_by_month"
  | "category_by_month";
export type BarsChartId =
  | "expenses_by_category"
  | "income_by_category"
  | "balance_by_account"
  | "paid_by_supplier"
  | "receivable_by_client"
  | "payable_by_supplier"
  | "payable_by_category";
export type ChartId = ColumnsChartId | BarsChartId;
export type ChartPeriod = "this_month" | "last_month" | "this_year";
export type ChartOptions = {
  months?: number;
  account_id?: string;
  category_id?: string;
  period?: ChartPeriod;
};
export type ChartCard = {
  id: string;
  kind: "chart";
  title: string;
  width: number;
  ready: { chart: ChartId; options: ChartOptions };
  grid?: Place;
  model?: string;
  phone?: number;
};
export type ChartDelay = "30" | "60" | "90" | "over_90";
export type ChartColumn = {
  kind: "month" | "overdue" | "later" | "late";
  month?: string;
  in_progress?: boolean;
  days?: ChartDelay;
};
export type ChartPoint = { value: string | null; reason?: "no_account" | "too_large" };
export type SeriesKey =
  | "money_in"
  | "money_out"
  | "balance"
  | "to_receive"
  | "to_pay"
  | "left"
  | "expected"
  | "expenses"
  | "category"
  | "value";
export type ChartSeries = { key: SeriesKey; label: string | null; points: ChartPoint[] };
export type ChartNote =
  | "transfers_left_out"
  | "one_account"
  | "not_profit"
  | "expected_cash"
  | "payroll_hidden"
  | "payroll_left_out"
  | "grain_and_withheld_left_out"
  | "money_dated_ahead"
  | "offsets_included";
export type ColumnsChart = {
  shape: "columns";
  empty: boolean;
  notes: ChartNote[];
  columns: ChartColumn[];
  series: ChartSeries[];
};
export type BarNameCode = "personnel" | "no_partner" | "hidden";
export type BarName = { text: string } | { code: BarNameCode };
export type ChartBar = { key: string; name: BarName; value: string };
export type BarsChart = {
  shape: "bars";
  empty: boolean;
  notes: ChartNote[];
  bars: ChartBar[];
  rest: { count: number; value: string } | null;
  total: { value: string; kind: "all" | "without_personnel" } | null;
  period: { from: string; to: string } | null;
  left_out: number;
  without_price: BarName[];
};
export type ChartData = ColumnsChart | BarsChart;
export type ChartValue = CardValue & { chart: ChartData | null };
export type Comparison = { month: string; value: string; difference: string };
export type NumberHistory = CardValue & { chart: ColumnsChart | null; comparison: Comparison | null };
export type CategoryKind = "income" | "expense";
export type ChartNames = { account?: string | null; categoryKind?: CategoryKind };
