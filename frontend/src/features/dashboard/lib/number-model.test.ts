import { describe, expect, it } from "vitest";

import type { Card, Formula, LayoutCard, MetricLeaf } from "../api/types";
import { aChartCard, aHistory, catalogWithPast, months } from "../test/chart-factories";
import { aCard, aCatalog, anUnsupportedCard, BALANCE, cardId, IDS, RECEIVABLE } from "../test/dashboard-factories";
import { isKnownHistory } from "./known-chart";
import { hasPastValues, numberModel } from "./number-model";

const uses = (position: number): Formula => ({ card: cardId(position) });
const LOUSA: Formula = { metric: "finance.board_price", params: { product_id: IDS.soy } };
const stock = (params: MetricLeaf["params"]): Formula => ({
  metric: "inventory.stock",
  params: { product_id: IDS.soy, owner: "company", ...params },
});
const offered = (formula: Formula, change: Partial<Card> = {}, cards: LayoutCard[] = []) =>
  hasPastValues(aCard(1, { formula, ...change }), catalogWithPast(), cards);

describe("a number with past months", () => {
  it.each<[string, Formula]>([
    ["the balance", BALANCE],
    ["a sum with a fixed number", { op: "add", args: [BALANCE, { const: "10" }] }],
    ["a function", { fn: "max", args: [BALANCE, { const: "0" }] }],
    ["a condition", { fn: "if", args: [{ cmp: "gt", args: [BALANCE, { const: "0" }] }, BALANCE, { const: "0" }] }],
    ["the lousa", LOUSA],
    ["the stock of a harvest", stock({ harvest: IDS.soyPast })],
    ["the stock of the harvest in progress of a type", stock({ season: "first" })],
    ["the stock of a product without harvests", stock({ product_id: IDS.diesel })],
    ["the stock at the lousa", { op: "mul", args: [stock({ season: "first" }), LOUSA] }],
  ])("is offered for %s", (_, formula) => {
    expect(offered(formula)).toBe(true);
  });

  it.each<[string, Formula]>([
    ["a total of today", RECEIVABLE],
    ["a total of today in a function", { fn: "sum", args: [BALANCE, RECEIVABLE] }],
    ["a total of today in a condition", { fn: "if", args: [{ cmp: "gt", args: [RECEIVABLE, BALANCE] }, BALANCE, BALANCE] }],
    ["only a fixed number", { const: "10" }],
    ["the stock of third parties", stock({ harvest: IDS.soyPast, owner: "third_parties" })],
    ["a stock with a value for each harvest", stock({})],
    ["the same, by name", stock({ harvest: "current" })],
  ])("is not offered for %s", (_, formula) => {
    expect(offered(formula)).toBe(false);
  });

  it("is not offered as a percentage, nor when the catalog does not offer it", () => {
    expect(offered(BALANCE, { format: "integer" })).toBe(true);
    expect(offered(BALANCE, { format: "percent" })).toBe(false);
    expect(hasPastValues(aCard(1), aCatalog())).toBe(false);
    const past = catalogWithPast();
    const hidden = (id: string) => ({
      ...past,
      metrics: past.metrics.map((metric) => (metric.id === id ? { ...metric, reads: ["now" as const] } : metric)),
    });
    const both = aCard(1, { formula: { op: "div", args: [BALANCE, LOUSA] } });
    expect(hasPastValues(both, past)).toBe(true);
    expect(hasPastValues(both, hidden("finance.board_price"))).toBe(false);
    expect(hasPastValues(both, hidden("finance.account_balance"))).toBe(false);
  });

  it("follows the cards used, one inside the other", () => {
    const second = aCard(2, { formula: { op: "add", args: [BALANCE, uses(3)] } });
    expect(offered(uses(2), {}, [second, aCard(3)])).toBe(true);
    expect(offered(uses(2), {}, [second, aCard(3, { formula: RECEIVABLE })])).toBe(false);
    expect(offered(uses(2), {}, [second])).toBe(false);
    expect(offered(uses(2), {}, [second, anUnsupportedCard(3)])).toBe(false);
    expect(offered(uses(2), {}, [{ ...aChartCard("expected_cash"), id: cardId(2) }])).toBe(false);
  });

  it("takes the richest model that fits, or the chosen one while it fits", () => {
    expect(numberModel({ w: 6, h: 4 }, true)).toBe("number_chart");
    expect(numberModel({ w: 4, h: 3 }, true)).toBe("number_comparison");
    expect(numberModel({ w: 6, h: 4 }, false)).toBe("number_details");
    expect(numberModel({ w: 3, h: 2 }, true)).toBe("number");
    expect(numberModel({ w: 12, h: 4 }, true, "number")).toBe("number");
    expect(numberModel({ w: 4, h: 3 }, true, "number_chart")).toBe("number_comparison");
  });
});

describe("the answer with the past months", () => {
  const answer = aHistory("70000.00", "60000.00", { difference: "10000.00" });
  const chart = answer.chart!;
  const comparison = answer.comparison!;
  const isCurrent = (index: number) => ({ columns: chart.columns.map((column, at) => ({ ...column, in_progress: at === index })) });

  it("is read", () => {
    expect(isKnownHistory(answer)).toBe(true);
    expect(isKnownHistory({ ...answer, comparison: null })).toBe(true);
    for (const unit of ["none", "sc", "product_unit", "brl_per_sc"] as const) {
      expect(isKnownHistory({ ...answer, unit })).toBe(true);
    }
    expect(isKnownHistory(aHistory("1.0000", null, { reason: "division_by_zero" }))).toBe(true);
  });

  it.each<[string, object]>([
    ["an unknown unit", { unit: "bushel" }],
    ["no unit", { unit: null }],
    ["no value of today", { value: null }],
    ["no chart", { chart: null }],
    ["another value of last month", { comparison: { ...comparison, value: "60000.01" } }],
    ["another month", { comparison: { ...comparison, month: "2026-10" } }],
    ["a difference that is not a number", { comparison: { ...comparison, difference: "+10" } }],
    ["fewer months", { chart: { ...chart, columns: months("2026-08", 5) } }],
    ["a column that is not a month", { chart: { ...chart, columns: [{ kind: "overdue" }, ...chart.columns.slice(1)] } }],
    ["no month in progress", { chart: { ...chart, ...isCurrent(-1) } }],
    ["another month in progress", { chart: { ...chart, ...isCurrent(4) } }],
    ["another series", { chart: { ...chart, series: [{ ...chart.series[0], key: "balance" }] } }],
  ])("is not read with %s", (_, change) => {
    expect(isKnownHistory({ ...answer, ...change } as never)).toBe(false);
  });
});
