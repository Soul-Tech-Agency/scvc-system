import { describe, expect, it } from "vitest";

import type { MetricLeaf, MetricParams, PlainFormula } from "../api/types";
import { aCatalog, BALANCE, IDS, PAYABLE, RECEIVABLE } from "../test/dashboard-factories";
import { readFormula } from "./readout";
import { changeMetric, changeProduct, leafOfTerm, newMeasure, termOfLeaf } from "./rows";

const catalog = aCatalog();

const stock = (params: MetricParams): MetricLeaf => ({ metric: "inventory.stock", params });
const fixed = (value: string): PlainFormula => ({ const: value });

describe("leafOfTerm", () => {
  it("sends the harvest filters only for a grain product", () => {
    const start = changeMetric(newMeasure(), "inventory.stock", catalog);
    expect(leafOfTerm(changeProduct(start, IDS.soy, catalog), catalog)).toEqual(
      stock({ product_id: IDS.soy, owner: "company", harvest: "current", unit: "sc" }),
    );
    expect(leafOfTerm(changeProduct(start, IDS.diesel, catalog), catalog)).toEqual(
      stock({ product_id: IDS.diesel, owner: "company" }),
    );
  });

  it("sends the type only with the current harvest", () => {
    const start = changeProduct(changeMetric(newMeasure(), "inventory.stock", catalog), IDS.soy, catalog);
    const typed = { ...start, filters: { ...start.filters, season: "none" as const } };
    const old = { ...start, filters: { ...start.filters, season: "first" as const, harvest: IDS.soyPast } };
    expect(leafOfTerm(typed, catalog)).toMatchObject({ params: { harvest: "current", season: "none" } });
    expect(leafOfTerm(old, catalog)).toEqual(
      stock({ product_id: IDS.soy, owner: "company", harvest: IDS.soyPast, unit: "sc" }),
    );
  });

  it.each<[string, MetricLeaf]>([
    ["without filters", BALANCE],
    ["with a date", { metric: "finance.payable_open", params: { due_until: "2026-12-31" } }],
    ["of a grain", stock({ product_id: IDS.soy, harvest: "current", season: "first", owner: "third_parties", unit: "kg" })],
    ["of a product without harvest", stock({ product_id: IDS.diesel, owner: "company" })],
    ["of a product that is gone", stock({ product_id: IDS.gone, owner: "company" })],
  ])("gives back the same measure %s", (_, leaf) => {
    expect(leafOfTerm(termOfLeaf(leaf, true), catalog)).toEqual(leaf);
  });
});

describe("changing a measure", () => {
  it("keeps the product and the harvest when the new measure has them", () => {
    const start = termOfLeaf(stock({ product_id: IDS.soy, harvest: IDS.soyPast, owner: "third_parties", unit: "t" }), true);
    const next = changeMetric(start, "finance.contracts_to_deliver", catalog);
    expect(next.filters).toMatchObject({ productId: IDS.soy, harvest: IDS.soyPast, owner: "company", unit: "sc" });
    const diesel = termOfLeaf(stock({ product_id: IDS.diesel }), true);
    expect(changeMetric(diesel, "finance.contracts_to_deliver", catalog).filters.productId).toBeNull();
  });

  it("goes back to the current harvest when the crop changes", () => {
    const start = termOfLeaf(stock({ product_id: IDS.soy, harvest: IDS.soyPast }), true);
    expect(changeProduct(start, IDS.corn, catalog).filters.harvest).toBe("current");
  });
});

describe("the readout", () => {
  it("shows the parentheses that the order of the account implies", () => {
    const formula: PlainFormula = { op: "add", args: [BALANCE, { op: "mul", args: [RECEIVABLE, fixed("0.10")] }] };
    expect(readFormula(formula, catalog)).toBe("Saldo das contas + (A receber em aberto × 0,10)");
  });

  it("shows the groups and the signs", () => {
    const formula: PlainFormula = { op: "div", args: [{ op: "sub", args: [BALANCE, PAYABLE] }, fixed("-1234.5")] };
    expect(readFormula(formula)).toBe("(Saldo das contas − A pagar em aberto) ÷ −1.234,5");
  });
});
