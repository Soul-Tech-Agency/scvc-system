import type {
  BarName,
  BarsChart,
  BarsChartId,
  ChartCard,
  ChartColumn,
  ChartData,
  ChartId,
  ChartPoint,
  ChartValue,
  ColumnsChart,
  ColumnsChartId,
  NumberHistory,
  SeriesKey,
} from "../api/chart-types";
import { CHART_DEFINITIONS } from "../lib/chart-model";
import type { Catalog } from "../api/types";
import { aCatalog, aValue, cardId, IDS } from "./dashboard-factories";

const NOT_CHOSEN = { product: null, harvest: null };
const DELAYS = ["30", "60", "90", "over_90"] as const;

export function aChartCard(chart: ChartId, change: Partial<ChartCard> = {}): ChartCard {
  const definition = CHART_DEFINITIONS[chart];
  return {
    id: cardId(1),
    kind: "chart",
    title: "Meu gráfico",
    width: 2,
    ready: {
      chart,
      options: {
        ...(definition.shape === "columns" && definition.columns === null ? { months: 6 } : {}),
        ...(definition.shape === "bars" && definition.hasPeriod ? { period: "this_month" as const } : {}),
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
    chosen: NOT_CHOSEN,
    ...change,
  };
}

const HALF_YEAR = months("2026-07", 6);
const NEXT_MONTHS = months("2026-12", 6, false);

export const SAMPLE_CHARTS: Record<ColumnsChartId, ColumnsChart> = {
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

export function barsChart(
  bars: readonly (readonly [string | Extract<BarName, { code: string }>, string])[],
  change: Partial<BarsChart> = {},
): BarsChart {
  return {
    shape: "bars",
    bars: bars.map(([name, value], index) => ({
      key: `bar-${index}`,
      name: typeof name === "string" ? { text: name } : name,
      value,
    })),
    rest: null,
    total: null,
    period: null,
    left_out: 0,
    without_price: [],
    notes: [],
    empty: false,
    chosen: NOT_CHOSEN,
    ...change,
  };
}

const DECEMBER = { from: "2026-12-01", to: "2026-12-31" };

export const SAMPLE_BARS: Record<BarsChartId, BarsChart> = {
  expenses_by_category: barsChart(
    [
      [{ code: "personnel" }, "84200.00"],
      ["Óleo diesel", "41870.55"],
      ["Fretes", "28300.00"],
      ["Manutenção de máquinas", "19640.10"],
      ["Energia elétrica", "12480.32"],
      ["Secagem", "9310.00"],
      ["Seguros", "6200.00"],
    ],
    {
      rest: { count: 5, value: "10570.18" },
      total: { kind: "all", value: "212571.15" },
      period: DECEMBER,
      notes: ["grain_and_withheld_left_out", "offsets_included"],
    },
  ),
  income_by_category: barsChart([["Venda de grãos", "210480.75"]], {
    total: { kind: "all", value: "210480.75" },
    period: DECEMBER,
    notes: ["offsets_included"],
  }),
  balance_by_account: barsChart(
    [
      ["Banco Exemplo", "148200.55"],
      ["Cooperativa Modelo", "52910.45"],
      ["Caixa da fazenda", "-35780.00"],
      ["Conta parada", "0.00"],
    ],
    { total: { kind: "all", value: "165331.00" } },
  ),
  paid_by_supplier: barsChart(
    [
      ["Posto Modelo", "38400.00"],
      [{ code: "no_partner" }, "12150.40"],
      [{ code: "removed_partner" }, "4300.00"],
    ],
    {
      rest: { count: 2, value: "1900.00" },
      total: { kind: "without_personnel", value: "56750.40" },
      period: DECEMBER,
      notes: ["payroll_left_out", "grain_and_withheld_left_out", "offsets_included"],
    },
  ),
  receivable_by_client: barsChart(
    [
      ["Comprador Exemplo", "96210.00"],
      [{ code: "no_partner" }, "8400.00"],
    ],
    { total: { kind: "all", value: "104610.00" } },
  ),
  payable_by_supplier: barsChart(
    [
      ["Oficina Modelo", "18200.00"],
      [{ code: "no_partner" }, "2100.00"],
    ],
    { total: { kind: "without_personnel", value: "20300.00" }, notes: ["payroll_left_out"] },
  ),
  payable_by_category: barsChart(
    [
      ["Fretes", "14900.00"],
      ["Energia elétrica", "5400.00"],
    ],
    { total: { kind: "without_personnel", value: "20300.00" }, notes: ["payroll_left_out"] },
  ),
};

export function aChartValue(chart: ChartData | null, change: Partial<ChartValue> = {}): ChartValue {
  return { ...aValue({ value: null }), chart, comparison: null, ...change };
}

export const FUEL = "00000000-0000-4000-8000-0000000000f1";

export function catalogWithCharts(change: Partial<Catalog> = {}): Catalog {
  const charts = Object.entries(CHART_DEFINITIONS).map(([id, { shape }]) => ({
    id: id as ChartId,
    shape,
    options: [],
    customizable: false,
  }));
  return aCatalog({ charts, categories: [{ id: FUEL, name: "Óleo diesel", kind: "expense" }], ...change });
}

export function catalogWithPast(): Catalog {
  const catalog = aCatalog();
  return { ...catalog, metrics: catalog.metrics.map((metric) => ({ ...metric, reads: ["now", "month_end"] })) };
}

export function aHistory(
  value: string,
  past: string | null,
  {
    difference = "0.00",
    reason = "no_account",
    notes = [],
  }: { difference?: string; reason?: NonNullable<ChartPoint["reason"]>; notes?: ColumnsChart["notes"] } = {},
): NumberHistory {
  const chart = columnsChart(HALF_YEAR, [["value", [null, "39240.40", "-24489.85", "0.00", past, value]]], { notes });
  if (past === null) chart.series[0].points[4] = { value: null, reason };
  return {
    ...aValue({ value }),
    chart,
    comparison: past === null ? null : { month: "2026-11", value: past, difference },
  };
}
