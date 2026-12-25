import type {
  ChartCard,
  ChartColumn,
  ChartId,
  ChartValue,
  ColumnsChart,
  SeriesKey,
} from "../api/chart-types";
import { CHART_DEFINITIONS } from "../lib/chart-model";
import { aValue, cardId, IDS } from "./dashboard-factories";

const DELAYS = ["30", "60", "90", "over_90"] as const;

export function aChartCard(chart: ChartId, change: Partial<ChartCard> = {}): ChartCard {
  const hasMonths = CHART_DEFINITIONS[chart].columns === null;
  return {
    id: cardId(1),
    kind: "chart",
    title: "Meu gráfico",
    width: 2,
    ready: {
      chart,
      options: {
        ...(hasMonths ? { months: 6 } : {}),
        ...(chart === "category_by_month" ? { category_id: IDS.gone } : {}),
      },
    },
    ...change,
  };
}

export function months(from: string, count: number, hasCurrent = true): ChartColumn[] {
  const [year, month] = from.split("-").map(Number);
  return Array.from({ length: count }, (_, index) => ({
    kind: "month",
    month: new Date(Date.UTC(year, month - 1 + index, 1)).toISOString().slice(0, 7),
    in_progress: hasCurrent && index === count - 1,
  }));
}

export function columnsChart(
  columns: ChartColumn[],
  series: readonly [SeriesKey, readonly (string | null)[]][],
  change: Partial<ColumnsChart> = {},
): ColumnsChart {
  return {
    shape: "columns",
    columns,
    series: series.map(([key, values]) => ({
      key,
      label: null,
      points: values.map((value) => (value === null ? { value, reason: "no_account" } : { value })),
    })),
    notes: [],
    empty: false,
    ...change,
  };
}

const HALF_YEAR = months("2026-07", 6);
const NEXT_MONTHS = months("2026-12", 6, false);

export const SAMPLE_CHARTS: Record<ChartId, ColumnsChart> = {
  money_in_and_out: columnsChart(
    HALF_YEAR,
    [
      ["money_in", ["412300.00", "388150.40", "0.00", "501220.10", "467900.00", "210480.75"]],
      ["money_out", ["358900.00", "402310.00", "310450.25", "422800.00", "398640.00", "187320.00"]],
    ],
    { notes: ["transfers_left_out"] },
  ),
  account_balance_by_month: columnsChart(HALF_YEAR, [
    ["balance", [null, "39240.40", "-24489.85", "0.00", "172170.25", "195331.00"]],
  ]),
  open_by_due_month: columnsChart(
    [{ kind: "overdue" }, ...NEXT_MONTHS, { kind: "later" }],
    [
      ["to_receive", ["18400.00", "96210.00", "142000.00", "88000.00", "61500.00", "0.00", "24000.00", "310000.00"]],
      ["to_pay", ["7250.90", "64380.00", "118200.00", "93400.00", "40100.00", "22800.00", "0.00", "150000.00"]],
    ],
  ),
  money_left_by_month: columnsChart(
    HALF_YEAR,
    [["left", ["53400.00", "-14159.60", "-114750.25", "78420.10", "69260.00", "-23160.75"]]],
    { notes: ["not_profit", "transfers_left_out"] },
  ),
  expected_cash: columnsChart(
    [...NEXT_MONTHS, { kind: "later" }],
    [["expected", ["238310.10", "262110.10", "256710.10", "278110.10", "255310.10", "279310.10", "439310.10"]]],
    { notes: ["expected_cash"] },
  ),
  overdue_by_delay: columnsChart(
    DELAYS.map((days) => ({ kind: "late", days })),
    [
      ["to_receive", ["12400.00", "3800.00", "0.00", "2200.00"]],
      ["to_pay", ["6100.90", "1150.00", "0.00", "0.00"]],
    ],
  ),
  expenses_by_month: columnsChart(
    HALF_YEAR,
    [["expenses", ["198400.00", "221300.40", "187650.00", "240120.00", "205900.00", "212571.15"]]],
    { notes: ["payroll_hidden", "grain_and_withheld_left_out", "offsets_included"] },
  ),
  category_by_month: columnsChart(
    HALF_YEAR,
    [["category", ["21400.00", "33800.00", "19750.00", "42600.00", "30100.00", "28300.00"]]],
    { notes: ["payroll_left_out", "offsets_included"] },
  ),
};

export function aChartValue(chart: ColumnsChart | null, change: Partial<ChartValue> = {}): ChartValue {
  return { ...aValue({ value: null }), chart, ...change };
}
