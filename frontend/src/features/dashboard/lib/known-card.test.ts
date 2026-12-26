import { describe, expect, it } from "vitest";

import type { LayoutCard } from "../api/types";
import { aCard, anUnsupportedCard, BALANCE, IDS, RECEIVABLE } from "../test/dashboard-factories";
import { cardName, cardTitle, isKnownCard } from "./known-card";

const changed = (change: object) => ({ ...aCard(1), ...change }) as LayoutCard;

describe("isKnownCard", () => {
  it("knows a card with its place, its model and its order on the phone", () => {
    const placed = changed({ grid: { x: 0, y: 0, w: 5, h: 2 }, model: "from_a_newer_version", phone: 3 });
    expect(isKnownCard(placed)).toBe(true);
  });

  it.each([
    ["one metric", BALANCE],
    ["a fixed number", { const: "0.10" }],
    ["a metric with its filters", { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } }],
    ["a function", { fn: "sum", args: [BALANCE, BALANCE] }],
    ["another card", { card: IDS.corn }],
    ["every function, one inside the other", {
      fn: "if",
      args: [
        { cmp: "ge", args: [{ fn: "round", args: [BALANCE, { const: "2" }] }, { const: "0" }] },
        { fn: "if_error", args: [{ op: "div", args: [BALANCE, { card: IDS.corn }] }, { fn: "abs", args: [RECEIVABLE] }] },
        { fn: "max", args: [BALANCE, RECEIVABLE, { const: "1" }] },
      ],
    }],
    ["a formula", { op: "div", args: [{ op: "add", args: [BALANCE, { const: "1" }] }, RECEIVABLE] }],
  ])("knows a number card with %s", (_, formula) => {
    expect(isKnownCard(changed({ formula }))).toBe(true);
  });

  it.each<[string, object]>([
    ["a place, a model and an order", { grid: { x: 0, y: 0, w: 4, h: 2 }, model: "comparison", phone: 1 }],
    ["malformed ones", { grid: "x", model: null, phone: { order: [] } }],
  ])("knows a number card with a later version's fields: %s", (_, change) => {
    expect(isKnownCard(changed(change))).toBe(true);
    expect(isKnownCard(changed({ ...change, note: "x" }))).toBe(false);
  });

  it.each<[string, object]>([
    ["the unsupported kind", anUnsupportedCard(1)],
    ["another kind", { kind: "chart" }],
    ["no formula", { formula: undefined }],
    ["a null formula", { formula: null }],
    ["another format", { format: "money" }],
    ["another width", { width: 4 }],
    ["no title", { title: undefined }],
    ["another field", { note: "x" }],
    ["another operation", { formula: { op: "pow", args: [BALANCE, BALANCE] } }],
    ["another function", { formula: { fn: "median", args: [BALANCE, BALANCE] } }],
    ["a function with another number of parts", { formula: { fn: "abs", args: [BALANCE, BALANCE] } }],
    ["a function with another field", { formula: { fn: "sum", args: [BALANCE, BALANCE], where: 1 } }],
    ["another comparison", { formula: { fn: "if", args: [{ cmp: "like", args: [BALANCE, BALANCE] }, BALANCE, BALANCE] } }],
    ["a comparison outside of a condition", { formula: { fn: "sum", args: [{ cmp: "gt", args: [BALANCE, BALANCE] }, BALANCE] } }],
    ["a condition that is not a comparison", { formula: { fn: "if", args: [BALANCE, BALANCE, BALANCE] } }],
    ["a card chosen with something else", { formula: { card: IDS.corn, month: "2026-12" } }],
    ["an unknown function inside", { formula: { op: "add", args: [BALANCE, { fn: "median", args: [BALANCE, BALANCE] }] } }],
    ["an operation without args", { formula: { op: "add" } }],
    ["another shape inside", { formula: { op: "add", args: [BALANCE, { series: [] }] } }],
    ["another filter", { formula: { metric: "finance.sold", params: { of: "month" } } }],
    ["a filter that is not a text", { formula: { metric: "finance.sold", params: { harvest: 1 } } }],
  ])("does not know a card with %s", (_, change) => {
    expect(isKnownCard(changed(change))).toBe(false);
  });
});

describe("the name of a card", () => {
  it("is its title, or says that it has none", () => {
    const titled = anUnsupportedCard(1);
    expect([cardTitle(titled, [titled]), cardName(titled, [titled])]).toEqual(["Vendas por mês", "Vendas por mês"]);
    for (const title of [undefined, " ", 3]) {
      const card = changed({ title });
      expect([cardTitle(card, [card]), cardName(card, [card])]).toEqual(["Card sem título", "sem título"]);
    }
  });

  it("gets the position when two cards have no title", () => {
    const cards = [changed({ id: "a", title: "" }), aCard(2), changed({ id: "b", title: undefined })];
    expect(cards.map((card) => cardTitle(card, cards))).toEqual([
      "Card sem título (posição 1)",
      "Card 2",
      "Card sem título (posição 3)",
    ]);
    expect(cardName(cards[2], cards)).toBe("sem título (posição 3)");
  });
});
