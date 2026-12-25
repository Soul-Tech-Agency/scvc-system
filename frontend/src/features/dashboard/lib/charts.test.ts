import { describe, expect, it } from "vitest";

import type { ChartId } from "../api/chart-types";
import { aChartCard, aChartValue, columnsChart, months, SAMPLE_CHARTS } from "../test/chart-factories";
import { CHART_DEFINITIONS, chartModel, currentColumn } from "./chart-model";
import { scaleOf, shortMoney } from "./chart-scale";
import { chartSentence, chartSubtitle, columnName, noteTexts, seriesName } from "./chart-text";
import { isKnownChartValue } from "./known-chart";

const SPACE = "\u00a0";
const CHART_IDS = Object.keys(CHART_DEFINITIONS) as ChartId[];

describe("the model of a size", () => {
  it.each([
    [4, 3, 6, "chart_small"],
    [12, 3, 6, "chart_small"],
    [5, 8, 6, "chart_small"],
    [6, 4, 6, "chart"],
    [6, 8, 8, "chart"],
    [12, 5, 12, "chart"],
    [7, 8, 12, "chart_small"],
    [8, 4, 12, "chart"],
    [8, 6, 12, "chart_table"],
    [12, 8, 6, "chart_table"],
  ])("%i by %i with %i columns", (w, h, columns, model) => {
    expect(chartModel({ w, h }, columns)).toBe(model);
  });

  it("keeps the chosen model while it fits, and an unknown one is automatic", () => {
    expect(chartModel({ w: 8, h: 6 }, 6, "chart_small")).toBe("chart_small");
    expect(chartModel({ w: 6, h: 4 }, 6, "chart_table")).toBe("chart");
    expect(chartModel({ w: 6, h: 4 }, 6, "chart_pie")).toBe("chart");
  });
});

describe("the current column", () => {
  it("is the month in progress, the first month to come, or the first column", () => {
    expect(currentColumn(SAMPLE_CHARTS.money_in_and_out.columns)).toBe(5);
    expect(currentColumn(SAMPLE_CHARTS.open_by_due_month.columns)).toBe(1);
    expect(currentColumn(SAMPLE_CHARTS.overdue_by_delay.columns)).toBe(0);
  });
});

describe("the answer of a chart", () => {
  it.each(CHART_IDS)("reads the answer of %s", (id) => {
    expect(isKnownChartValue(aChartCard(id), aChartValue(SAMPLE_CHARTS[id]))).toBe(true);
  });

  it.each([
    ["another shape", { shape: "bars" }],
    ["an unknown note", { notes: ["estimated"] }],
    ["fewer columns", { columns: months("2026-07", 5) }],
    ["an unknown column", { columns: [...months("2026-07", 5), { kind: "week" }] }],
    ["an unknown series", { series: [{ key: "profit", label: null, points: [] }] }],
    ["a series with fewer points", { series: [{ key: "expenses", label: null, points: [{ value: "1.00" }] }] }],
    ["a number that is not text", { series: [{ key: "expenses", label: null, points: Array(6).fill({ value: 1 }) }] }],
    ["a missing value without a reason", { series: [{ key: "expenses", label: null, points: Array(6).fill({ value: null }) }] }],
  ])("does not read %s", (_, change) => {
    const chart = { ...SAMPLE_CHARTS.expenses_by_month, ...change } as never;
    expect(isKnownChartValue(aChartCard("expenses_by_month"), aChartValue(chart))).toBe(false);
  });

  it("does not read a chart this version does not know", () => {
    const card = aChartCard("expenses_by_month", { ready: { chart: "balance_by_account" as ChartId, options: {} } });
    expect(isKnownChartValue(card, aChartValue(SAMPLE_CHARTS.expenses_by_month))).toBe(false);
  });
});

describe("the scale", () => {
  it("ends at a round number and always has zero", () => {
    expect(scaleOf([412300, 388150])).toEqual({ high: 500000, low: 0, range: 500000 });
    expect(scaleOf([78420, -14750, null])).toEqual({ high: 80000, low: -15000, range: 95000 });
    expect(scaleOf([-10, -20])).toEqual({ high: 0, low: -20, range: 20 });
    expect(scaleOf([800, -1])).toEqual({ high: 800, low: -100, range: 900 });
    expect(scaleOf([0, null])).toEqual({ high: 0, low: 0, range: 1 });
  });

  it("is written short", () => {
    expect(shortMoney(500000)).toBe(`R$${SPACE}500${SPACE}mil`);
    expect(shortMoney(-1_500_000)).toBe(`−R$${SPACE}1,5${SPACE}mi`);
  });
});

describe("the texts of a chart", () => {
  it("says the account and the months", () => {
    const all = aChartCard("money_in_and_out");
    const one = aChartCard("money_in_and_out", {
      ready: { chart: "money_in_and_out", options: { months: 12, account_id: "a" } },
    });
    expect(chartSubtitle(all, {})).toBe("Todas as contas · Últimos 6 meses");
    expect(chartSubtitle(one, { account: "Banco Exemplo" })).toBe("Conta: Banco Exemplo · Últimos 12 meses");
    expect(chartSubtitle(one, {})).toBe("Últimos 12 meses");
    expect(chartSubtitle(aChartCard("expected_cash"), {})).toBeNull();
  });

  it("sums the chart up in one sentence", () => {
    const card = aChartCard("expenses_by_month", { title: "Despesas" });
    expect(chartSentence(card, SAMPLE_CHARTS.expenses_by_month)).toBe(
      "Despesas, de julho de 2026 a dezembro de 2026. Os valores estão na tabela abaixo.",
    );
  });

  it("names the columns and the series", () => {
    expect(months("2026-12", 2).map(columnName)).toEqual(["dez/26", "jan/27"]);
    expect(columnName({ kind: "late", days: "over_90" })).toBe("Mais de 90 dias");
    expect(seriesName("category", { categoryKind: "income" })).toBe("Recebido");
    expect(seriesName("category", {})).toBe("Valor");
  });

  it("keeps in an empty chart only the notes on what was left out", () => {
    const card = aChartCard("category_by_month");
    const chart = SAMPLE_CHARTS.category_by_month;
    expect(noteTexts(chart, card, { categoryKind: "expense" })).toHaveLength(2);
    expect(noteTexts(chart, card, {})[1]).toBe(
      "Inclui contas quitadas sem movimentar dinheiro, como na troca por grão.",
    );
    expect(noteTexts(columnsChart([], [], { ...chart, empty: true }), card, { categoryKind: "expense" })).toEqual([
      "Contas de pessoal não entram neste gráfico.",
    ]);
  });
});
