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
    ["a function", { formula: { fn: "sum", args: [BALANCE, BALANCE] } }],
    ["another card", { formula: { card: IDS.corn } }],
    ["a function inside", { formula: { op: "add", args: [BALANCE, { fn: "abs", args: [BALANCE] }] } }],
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
