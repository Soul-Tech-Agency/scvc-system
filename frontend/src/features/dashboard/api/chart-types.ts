import type { Place } from "../lib/grid/geometry";
import type { CardValue } from "./types";

export type ChartId =
  | "money_in_and_out"
  | "account_balance_by_month"
  | "open_by_due_month"
  | "money_left_by_month"
  | "expected_cash"
  | "overdue_by_delay"
  | "expenses_by_month"
  | "category_by_month";
export type ChartOptions = { months?: number; account_id?: string; category_id?: string };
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
  | "category";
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
export type ChartValue = CardValue & { chart: ColumnsChart | null };
export type CategoryKind = "income" | "expense";
export type ChartNames = { account?: string | null; categoryKind?: CategoryKind };
