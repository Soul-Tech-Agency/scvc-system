import type {
  BarsChart,
  Catalog,
  ChartCard,
  ChartColumn,
  ChartData,
  ChartId,
  ChartPoint,
  ChartValue,
  ColumnsChart,
  SeriesKey,
} from "../api/types";
import { CHART_DEFINITIONS, CHART_IDS, defaultOptions, suggestedChartTitle } from "../lib/charts";
import { aCatalog, aValue, cardId, IDS } from "./dashboard-factories";

export const CATEGORY = {
  freight: "01960000-0000-7000-8000-000000000501",
  drying: "01960000-0000-7000-8000-000000000502",
};

const CHOSEN = { product: null, harvest: null };
const DELAYS = ["30", "60", "90", "over_90"] as const;

export function aChartCard(position: number, chart: ChartId, change: Partial<ChartCard> = {}): ChartCard {
  const options = {
    ...defaultOptions(chart),
    ...(chart === "category_by_month" ? { category_id: CATEGORY.freight } : {}),
  };
  return {
    id: cardId(position),
    kind: "chart",
    title: suggestedChartTitle(chart, { category: "Fretes" }),
    width: 2,
    ready: { chart, options },
    ...change,
  };
}

export function months(from: string, count: number, inProgress: "first" | "last" = "last"): ChartColumn[] {
  const [year, month] = from.split("-").map(Number);
  return Array.from({ length: count }, (_, index) => ({
    kind: "month",
    month: new Date(Date.UTC(year, month - 1 + index, 1)).toISOString().slice(0, 7),
    in_progress: index === (inProgress === "last" ? count - 1 : 0),
  }));
}

const points = (values: readonly (string | null)[]): ChartPoint[] =>
  values.map((value) => (value === null ? { value, reason: "no_account" } : { value }));

export function columnsChart(
  columns: ChartColumn[],
  series: readonly [SeriesKey, readonly (string | null)[]][],
  change: Partial<ColumnsChart> = {},
): ColumnsChart {
  return {
    shape: "columns",
    columns,
    series: series.map(([key, values]) => ({ key, label: null, points: points(values) })),
    notes: [],
    chosen: CHOSEN,
    empty: false,
    ...change,
  };
}

export function barsChart(bars: readonly [string, string][], change: Partial<BarsChart> = {}): BarsChart {
  return {
    shape: "bars",
    bars: bars.map(([name, value], index) => ({
      key: `bar-${index}`,
      name: name === "personnel" ? { code: "personnel" } : { text: name },
      value,
    })),
    rest: null,
    total: null,
    period: null,
    left_out: 0,
    without_price: [],
    notes: [],
    chosen: CHOSEN,
    empty: false,
    ...change,
  };
}

const HALF_YEAR = months("2026-07", 6);
const NEXT_MONTHS = months("2026-12", 6, "first");
const DECEMBER = { from: "2026-12-01", to: "2026-12-31" };

export const SAMPLE_CHARTS: Record<ChartId, ChartData> = {
  money_in_and_out: columnsChart(
    HALF_YEAR,
    [
      ["money_in", ["412300.00", "388150.40", "295700.00", "501220.10", "467900.00", "210480.75"]],
      ["money_out", ["358900.00", "402310.00", "310450.25", "422800.00", "398640.00", "187320.00"]],
    ],
    { notes: ["transfers_left_out"] },
  ),
  account_balance_by_month: columnsChart(HALF_YEAR, [
    ["balance", [null, "39240.40", "-24489.85", "102910.25", "172170.25", "195331.00"]],
  ]),
  open_by_due_month: columnsChart(
    [{ kind: "overdue" }, ...NEXT_MONTHS, { kind: "later" }],
    [
      ["to_receive", ["18400.00", "96210.00", "142000.00", "88000.00", "61500.00", "0.00", "24000.00", "310000.00"]],
      ["to_pay", ["7250.90", "64380.00", "118200.00", "93400.00", "40100.00", "22800.00", "0.00", "150000.00"]],
    ],
  ),
  expenses_by_category: barsChart(
    [
      ["personnel", "84200.00"],
      ["Óleo diesel", "41870.55"],
      ["Fretes", "28300.00"],
      ["Manutenção de máquinas", "19640.10"],
      ["Energia elétrica", "12480.32"],
      ["Secagem", "9310.00"],
      ["Seguros", "6200.00"],
      ["Sacaria", "3150.00"],
    ],
    {
      rest: { count: 5, value: "7420.18" },
      total: { kind: "all", value: "212571.15" },
      period: DECEMBER,
      notes: ["grain_and_withheld_left_out", "offsets_included"],
    },
  ),
  money_left_by_month: columnsChart(
    HALF_YEAR,
    [["left", ["53400.00", "-14159.60", "-14750.25", "78420.10", "69260.00", "23160.75"]]],
    { notes: ["not_profit"] },
  ),
  expected_cash: columnsChart(
    [...NEXT_MONTHS, { kind: "later" }],
    [["expected", ["238310.10", "262110.10", "256710.10", "278110.10", "255310.10", "279310.10", "439310.10"]]],
    { notes: ["expected_cash"] },
  ),
  balance_by_account: barsChart(
    [
      ["Banco Exemplo", "148200.55"],
      ["Cooperativa Modelo", "52910.45"],
      ["Caixa da fazenda", "-5780.00"],
    ],
    { total: { kind: "all", value: "195331.00" } },
  ),
  overdue_by_delay: columnsChart(
    DELAYS.map((days) => ({ kind: "late", days })),
    [
      ["to_receive", ["12400.00", "3800.00", "0.00", "2200.00"]],
      ["to_pay", ["6100.90", "1150.00", "0.00", "0.00"]],
    ],
  ),
  income_by_category: barsChart(
    [
      ["Venda de grãos", "184300.00"],
      ["Armazenagem", "22180.75"],
      ["Prestação de serviço", "4000.00"],
    ],
    { total: { kind: "all", value: "210480.75" }, period: DECEMBER, notes: ["offsets_included"] },
  ),
  expenses_by_month: columnsChart(
    HALF_YEAR,
    [["expenses", ["198400.00", "221300.40", "187650.00", "240120.00", "205900.00", "212571.15"]]],
    { notes: ["grain_and_withheld_left_out", "offsets_included"] },
  ),
  category_by_month: columnsChart(
    HALF_YEAR,
    [["category", ["21400.00", "33800.00", "19750.00", "42600.00", "30100.00", "28300.00"]]],
    { notes: ["offsets_included"] },
  ),
};

export function aChartValue(chart: ChartData | null, change: Partial<ChartValue> = {}): ChartValue {
  return { ...aValue({ value: null }), chart, ...change };
}

export function aChartCatalog(change: Partial<Catalog> = {}): Catalog {
  return aCatalog({
    charts: CHART_IDS.map((id) => ({
      id,
      shape: CHART_DEFINITIONS[id].shape,
      customizable: false,
      options: CHART_DEFINITIONS[id].options.map((name) => ({ name, required: name !== "account_id" })),
    })),
    categories: [
      { id: CATEGORY.freight, name: "Fretes", kind: "expense" },
      { id: CATEGORY.drying, name: "Secagem de terceiros", kind: "income" },
    ],
    accounts: [
      { id: IDS.account, name: "Banco Exemplo" },
      { id: IDS.gone, name: "Caixa da fazenda" },
    ],
    ...change,
  });
}
