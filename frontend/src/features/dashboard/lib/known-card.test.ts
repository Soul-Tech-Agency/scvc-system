import { describe, expect, it } from "vitest";

import type { LayoutCard } from "../api/types";
import { aCard, anUnsupportedCard, BALANCE, IDS, RECEIVABLE } from "../test/dashboard-factories";
import { cardTitle, isKnownCard } from "./known-card";

const changed = (change: object) => ({ ...aCard(1), ...change }) as LayoutCard;

describe("isKnownCard", () => {
  it.each([
    ["one metric", BALANCE],
    ["a fixed number", { const: "0.10" }],
    ["a metric with its filters", { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } }],
    ["a formula", { op: "div", args: [{ op: "add", args: [BALANCE, { const: "1" }] }, RECEIVABLE] }],
  ])("knows a number card with %s", (_, formula) => {
    expect(isKnownCard(changed({ formula }))).toBe(true);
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
    ["an operation without args", { formula: { op: "add" } }],
    ["another shape inside", { formula: { op: "add", args: [BALANCE, { series: [] }] } }],
    ["another filter", { formula: { metric: "finance.sold", params: { of: "month" } } }],
    ["a filter that is not a text", { formula: { metric: "finance.sold", params: { harvest: 1 } } }],
  ])("does not know a card with %s", (_, change) => {
    expect(isKnownCard(changed(change))).toBe(false);
  });
});

it("names a card without a title", () => {
  expect(cardTitle(anUnsupportedCard(1))).toBe("Vendas por mês");
  for (const title of [undefined, " ", 3]) expect(cardTitle(changed({ title }))).toBe("Card sem título");
});
