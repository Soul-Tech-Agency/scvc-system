import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Card, CatalogMetric, Formula, MetricLeaf } from "../api/types";
import { aCatalog, BALANCE } from "../test/dashboard-factories";
import { figureInfo, namedFigures } from "./formula-text/figure-words";
import { parseFormula } from "./formula-text/parse";
import { formulaPlainText, printFormula } from "./formula-text/print";
import { suggestionsFor } from "./formula-text/suggestions";
import { filterProblem, galleryGroups } from "./gallery";
import { metricLeavesOf } from "./leaves";

const { offer } = vi.hoisted(() => ({ offer: { creditCards: false } }));
vi.mock("@/lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offer.creditCards;
  },
}));

const NAME = "Total devido nos cartões";
const OWED: MetricLeaf = { metric: "finance.cards_owed" };
const READABLE = { accounts: true, products: true, harvests: true };
const owedMetric = { id: "finance.cards_owed", name: NAME, unit: "brl", params: [], reads: ["now"] } as CatalogMetric;
const base = aCatalog();
const catalog = {
  ...base,
  metrics: [...base.metrics.filter(({ id }) => id !== owedMetric.id), owedMetric],
};

const inGallery = () => galleryGroups(catalog).flatMap(({ items }) => items.map(({ label }) => label));
const inFormulas = () => suggestionsFor({ kind: "metric" }, "devido", catalog, true).map(({ label }) => label);
const typed = () => parseFormula(`[${NAME}]`, { figures: namedFigures([], catalog, READABLE), catalog });

beforeEach(() => {
  offer.creditCards = false;
});

describe("Total devido nos cartões", () => {
  it("is offered nowhere while credit cards are off", () => {
    expect(inGallery()).toContain("Saldo das contas");
    expect(inGallery()).not.toContain(NAME);
    expect(inFormulas()).toEqual([]);
    expect(typed().ok).toBe(false);
  });

  it("is in the gallery and in the formulas once credit cards are on", () => {
    offer.creditCards = true;
    expect(inGallery()).toContain(NAME);
    expect(inFormulas()).toEqual([NAME]);
    expect(typed()).toEqual({ ok: true, formula: OWED });
  });

  it.each<[string, Formula]>([
    ["alone", OWED],
    ["with another figure", { op: "sub", args: [BALANCE, OWED] }],
  ])("stays in a saved card, %s, while credit cards are off", (_, formula) => {
    const figures = namedFigures(metricLeavesOf(formula), catalog, READABLE);
    const text = formulaPlainText(printFormula(formula), (leaf) => figureInfo(leaf, catalog, READABLE).text);
    expect(text).toContain(NAME);
    expect(parseFormula(text, { figures, catalog })).toEqual({ ok: true, formula });
    expect(filterProblem({ title: "Cartões", formula } as Card, catalog, READABLE)).toBeNull();
  });
});
