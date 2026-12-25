import { describe, expect, it } from "vitest";

import type { MetricLeaf, MetricParams } from "../api/types";
import { aCatalog, BALANCE, IDS } from "../test/dashboard-factories";
import { termOfLeaf } from "./rows";
import { filterErrors, type Readable } from "./validation";

const ALL: Readable = { accounts: true, products: true, harvests: true };
const NONE: Readable = { accounts: false, products: false, harvests: false };

const messages = (leaf: MetricLeaf, { readable = ALL, alone = true } = {}) => [
  ...filterErrors(termOfLeaf(leaf, alone), alone, aCatalog(), readable).values(),
];
const stock = (params?: MetricParams): MetricLeaf => ({ metric: "inventory.stock", params });

describe("filterErrors", () => {
  it("accepts a complete measure", () => {
    expect(messages(BALANCE)).toEqual([]);
    expect(messages(stock({ product_id: IDS.soy, harvest: "current" }))).toEqual([]);
  });

  it("asks for the product, and not for the optional one", () => {
    expect(messages(stock())).toEqual(["Escolha o produto."]);
    expect(messages({ metric: "finance.receiving_capacity" })).toEqual([]);
  });

  it("asks for the type of harvest in a formula, naming the product", () => {
    expect(messages(stock({ product_id: IDS.corn, harvest: "current" }), { alone: false })).toEqual([
      "Escolha o tipo de safra para Milho.",
    ]);
  });

  it("points at what was removed, only when the member could see it", () => {
    const gone: [MetricLeaf, string][] = [
      [stock({ product_id: IDS.gone, harvest: "current" }), "Este produto não existe mais. Escolha outro."],
      [stock({ product_id: IDS.soy, harvest: IDS.gone }), "Esta safra não existe mais. Escolha outra."],
      [{ metric: BALANCE.metric, params: { account_id: IDS.gone } }, "Esta conta não existe mais. Escolha outra."],
    ];
    for (const [leaf, message] of gone) {
      expect(messages(leaf)).toEqual([message]);
      expect(messages(leaf, { readable: NONE })).toEqual([]);
    }
  });
});
