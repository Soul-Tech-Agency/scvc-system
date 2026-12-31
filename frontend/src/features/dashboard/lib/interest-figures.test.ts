import { describe, expect, it } from "vitest";

import type { CatalogMetric } from "../api/types";
import { aCatalog } from "../test/dashboard-factories";
import { figureInfo, namedFigures } from "./formula-text/figure-words";
import { parseFormula } from "./formula-text/parse";
import { galleryGroups } from "./gallery";
import { metricName } from "./metrics";

const READABLE = { accounts: true, products: true, harvests: true };
const FIGURES = [
  ["finance.interest_paid", "Juros e multas pagos no mês"],
  ["finance.interest_received", "Juros e multas recebidos no mês"],
  ["finance.discount_obtained", "Descontos obtidos no mês"],
  ["finance.discount_given", "Descontos dados no mês"],
] as const;

const base = aCatalog();
const catalog = {
  ...base,
  metrics: [
    ...base.metrics,
    ...FIGURES.map(([id, name]): CatalogMetric => ({ id, name, unit: "brl", params: [], reads: ["now"] })),
  ],
};

describe("interest and discounts of the month", () => {
  it("are offered under Dinheiro", () => {
    const money = galleryGroups(catalog).find(({ label }) => label === "Dinheiro");
    expect(money?.items.map(({ label }) => label)).toEqual(expect.arrayContaining(FIGURES.map(([, name]) => name)));
  });

  it.each(FIGURES)("%s has a name without the catalog and is read back from a formula", (metric, name) => {
    expect(metricName(metric)).toBe(name);
    expect(figureInfo({ metric }, catalog, READABLE)).toEqual({ text: name, problem: null });
    expect(parseFormula(`[${name}]`, { figures: namedFigures([], catalog, READABLE), catalog })).toEqual({
      ok: true,
      formula: { metric },
    });
  });
});
