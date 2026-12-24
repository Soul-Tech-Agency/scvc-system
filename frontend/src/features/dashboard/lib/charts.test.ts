import { describe, expect, it } from "vitest";

import type { ChartCard, LayoutCard } from "../api/types";
import { aChartCard, aChartValue, columnsChart, months, SAMPLE_CHARTS } from "../test/chart-factories";
import { aCard, IDS } from "../test/dashboard-factories";
import { scaleOf, shortMoney } from "./chart-scale";
import { chartSentence, chartSubtitle, columnName, noteTexts } from "./chart-text";
import { CHART_IDS, isChartCard, suggestedChartTitle } from "./charts";
import { isKnownChartValue } from "./known-chart";
import { shownWidths } from "./spans";

const SPACE = "\u00a0";

describe("a stored chart card", () => {
  it.each(CHART_IDS)("reads %s", (id) => {
    expect(isChartCard(aChartCard(1, id))).toBe(true);
  });

  it.each([
    ["another chart", { ready: { chart: "profit_by_month", options: {} } }],
    ["another option", { ready: { chart: "expected_cash", options: { months: 6 } } }],
    ["another number of months", { ready: { chart: "money_in_and_out", options: { months: 24 } } }],
    ["no category", { ready: { chart: "category_by_month", options: { months: 6 } } }],
    ["its own series", { series: [{ label: "Vendas" }] }],
    ["another width", { width: 1 }],
  ])("does not read %s", (_, change) => {
    const card = { ...aChartCard(1, "money_in_and_out"), ...change } as LayoutCard;
    expect(isChartCard(card)).toBe(false);
  });
});

describe("the answer of a chart", () => {
  it.each(CHART_IDS)("reads the answer of %s", (id) => {
    expect(isKnownChartValue(aChartCard(1, id), aChartValue(SAMPLE_CHARTS[id]))).toBe(true);
  });

  it.each([
    ["another shape", { shape: "pie" }],
    ["an unknown note", { notes: ["estimated"] }],
    ["fewer columns", { columns: months("2026-07", 5) }],
    ["an unknown column", { columns: [...months("2026-07", 5), { kind: "week" }] }],
    ["an unknown series", { series: [{ key: "profit", label: null, points: [] }] }],
  ])("does not read %s", (_, change) => {
    const card = aChartCard(1, "expenses_by_month");
    const chart = { ...SAMPLE_CHARTS.expenses_by_month, ...change } as never;
    expect(isKnownChartValue(card, aChartValue(chart))).toBe(false);
  });

  it("does not read a missing value without its reason", () => {
    const chart = columnsChart(months("2026-07", 6), [["expenses", ["1", "1", "1", "1", "1", "1"]]]);
    chart.series[0].points[2] = { value: null };
    expect(isKnownChartValue(aChartCard(1, "expenses_by_month"), aChartValue(chart))).toBe(false);
  });
});

describe("the scale", () => {
  it("ends at a round number and always has zero", () => {
    expect(scaleOf([412300, 388150])).toEqual({ high: 500000, low: 0, range: 500000 });
    expect(scaleOf([78420, -14750, null])).toEqual({ high: 80000, low: -15000, range: 95000 });
    expect(scaleOf([0, null])).toEqual({ high: 0, low: 0, range: 1 });
  });

  it("is written short", () => {
    expect(shortMoney(500000)).toBe(`R$${SPACE}500${SPACE}mil`);
    expect(shortMoney(-1_500_000)).toBe(`−R$${SPACE}1,5${SPACE}mi`);
    expect(shortMoney(80)).toBe(`R$${SPACE}80`);
  });
});

describe("the texts of a chart", () => {
  const catalog = { accounts: [{ id: IDS.account, name: "Banco Exemplo" }], categories: [] } as never;

  it("says the account and the months, and the period of the bars", () => {
    const money = aChartCard(1, "money_in_and_out");
    const ofOne: ChartCard = {
      ...money,
      ready: { chart: "money_in_and_out", options: { months: 6, account_id: IDS.account } },
    };
    expect(chartSubtitle(money, SAMPLE_CHARTS.money_in_and_out, undefined)).toBe("Todas as contas · Últimos 6 meses");
    expect(chartSubtitle(ofOne, SAMPLE_CHARTS.money_in_and_out, catalog)).toBe(
      "Conta: Banco Exemplo · Últimos 6 meses",
    );
    const bars = aChartCard(1, "expenses_by_category");
    expect(chartSubtitle(bars, SAMPLE_CHARTS.expenses_by_category, undefined)).toBe("Este mês: dezembro de 2026");
  });

  it("sums the chart up in one sentence", () => {
    expect(chartSentence(aChartCard(1, "expenses_by_month"), SAMPLE_CHARTS.expenses_by_month)).toBe(
      "Despesas por mês, de julho de 2026 a dezembro de 2026. Os valores estão na tabela abaixo.",
    );
  });

  it("names the columns", () => {
    expect(months("2026-12", 2).map(columnName)).toEqual(["dez/26", "jan/27"]);
    expect(columnName({ kind: "late", days: "over_90" })).toBe("Mais de 90 dias");
  });

  it("keeps in an empty chart only the notes on what was left out", () => {
    const card = aChartCard(1, "expenses_by_month");
    const notes = ["grain_and_withheld_left_out", "offsets_included"] as const;
    expect(noteTexts(notes, card, undefined)).toHaveLength(2);
    expect(noteTexts(notes, card, undefined, true)).toEqual([
      "Compra de grão e impostos retidos não entram neste gráfico.",
    ]);
  });

  it("suggests a title with what was chosen", () => {
    expect(suggestedChartTitle("money_in_and_out", { account: "Banco Exemplo" })).toBe(
      "Entradas e saídas por mês · Banco Exemplo",
    );
    expect(suggestedChartTitle("category_by_month")).toBe("");
    expect(suggestedChartTitle("category_by_month", { category: "Fretes" })).toBe("Fretes por mês");
  });
});

describe("the width a card is shown with", () => {
  const chart = (width: number) => aChartCard(1, "expected_cash", { width });
  const number = (width: number) => aCard(1, { width });

  it.each<[string, LayoutCard[], number[]]>([
    ["two medium charts each take a line, but the last one", [chart(2), chart(2)], [3, 2]],
    ["a medium chart with a small card beside it", [chart(2), number(1)], [2, 1]],
    ["a small card and a medium chart after it", [number(1), chart(2)], [1, 2]],
    ["a medium chart before a wide one", [chart(2), chart(3)], [3, 3]],
    ["a medium number before a medium chart", [number(2), chart(2)], [2, 2]],
    ["a medium chart after one that took the line", [chart(2), chart(2), number(1)], [3, 2, 1]],
  ])("%s", (_, cards, widths) => {
    expect(shownWidths(cards)).toEqual(widths);
  });
});
