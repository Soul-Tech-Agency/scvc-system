import { describe, expect, it } from "vitest";

import type { Catalog, Formula, MetricLeaf } from "../../api/types";
import { aCatalog, BALANCE, IDS, RECEIVABLE } from "../../test/dashboard-factories";
import { metricLeavesOf } from "../leaves";
import { figureInfo, leafKey, namedFigures } from "./figure-words";
import { findFigure, parseFormula } from "./parse";
import { formulaPlainText, printFormula } from "./print";

const READABLE = { accounts: true, products: true, harvests: true };
const stock = (params: MetricLeaf["params"] = {}): MetricLeaf => ({
  metric: "inventory.stock",
  params: { product_id: IDS.soy, owner: "company", harvest: "current", season: "first", unit: "sc", ...params },
});
const CASHBOX: MetricLeaf = { metric: "finance.account_balance", params: { account_id: IDS.account } };

function resolve(leaf: MetricLeaf, catalog: Catalog, readable = READABLE) {
  return findFigure(figureInfo(leaf, catalog, readable).text, namedFigures([leaf], catalog, readable));
}

describe("the names of the figures", () => {
  it.each<[string, Formula]>([
    ["figures without filters", { op: "add", args: [BALANCE, RECEIVABLE] }],
    ["figures with filters", { op: "div", args: [stock({ unit: "t", owner: "third_parties" }), stock({ season: "none" })] }],
    ["an account and a due date", { op: "sub", args: [CASHBOX, { ...RECEIVABLE, params: { due_until: "2026-12-31" } } as MetricLeaf] }],
    ["a fixed harvest", { op: "mul", args: [{ const: "0.10" }, stock({ harvest: IDS.soyPast, season: undefined })] }],
  ])("read %s back from [name] text", (_, formula) => {
    const catalog = aCatalog();
    const text = formulaPlainText(printFormula(formula), (leaf) => figureInfo(leaf, catalog, READABLE).text);
    const figures = namedFigures(metricLeavesOf(formula), catalog, READABLE);
    expect(parseFormula(text, { figures, catalog })).toEqual({ ok: true, formula });
  });

  it("never stand for one of two records that read the same", () => {
    const catalog = aCatalog();
    expect(resolve(CASHBOX, catalog)).toBe(CASHBOX);
    expect(resolve(stock(), catalog)).toEqual(stock());
    const [account] = catalog.accounts;
    const [soy] = catalog.products;
    const [harvest] = catalog.harvests;
    const fixed = stock({ harvest: harvest.id, season: undefined });
    expect(resolve(CASHBOX, aCatalog({ accounts: [account, { ...account, id: IDS.gone, name: "BANCO exemplo" }] }))).toBeNull();
    expect(resolve(stock(), aCatalog({ products: [...catalog.products, { ...soy, id: IDS.gone }] }))).toBeNull();
    expect(resolve(fixed, aCatalog({ harvests: [...catalog.harvests, { ...harvest, id: IDS.gone }] }))).toBeNull();
  });

  it("never stand for a hidden or a removed record", () => {
    const gone = stock({ product_id: IDS.gone });
    expect(resolve(gone, aCatalog())).toBeNull();
    expect(resolve(gone, aCatalog(), { ...READABLE, products: false })).toBeNull();
  });

  it("take empty filters as no filters", () => {
    expect(leafKey({ metric: "finance.account_balance", params: {} })).toBe(leafKey(BALANCE as MetricLeaf));
    expect(findFigure("Saldo das contas", namedFigures([{ ...BALANCE, params: {} } as MetricLeaf], aCatalog(), READABLE))).toEqual(BALANCE);
  });

  it("has a key for each card, apart from the metrics", () => {
    const keys = [{ card: IDS.soy }, { card: IDS.account }, BALANCE, stock()].map(leafKey);
    expect(new Set(keys).size).toBe(4);
    expect(leafKey({ card: IDS.soy })).toBe(keys[0]);
  });
});
