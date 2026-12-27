import { describe, expect, it } from "vitest";

import type { ChartId } from "../../api/chart-types";
import type { Card, Formula, LayoutCard } from "../../api/types";
import { aChartCard } from "../../test/chart-factories";
import { aCard, anUnsupportedCard, IDS } from "../../test/dashboard-factories";
import { CHART_DEFINITIONS, chartModel } from "../chart-model";
import { cardsInPlace, firstSize } from "./placed-cards";

const HARVESTS: Formula = { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } };
const ONE_SEASON: Formula = {
  metric: "inventory.stock",
  params: { product_id: IDS.corn, harvest: "current", season: "first" },
};

const placesOf = (cards: LayoutCard[]) =>
  cardsInPlace(cards).map(({ card, x, y, w, h }) => [card.title, x, y, w, h]);
const titled = (title: string, change: Partial<Card> = {}) => aCard(title.charCodeAt(0) - 64, { title, ...change });

describe("cardsInPlace", () => {
  it("places the cards of release 1 as in AC-70", () => {
    const cards = [titled("A"), titled("B"), titled("C", { width: 2 }), titled("D", { width: 3 }), titled("E")];
    expect(placesOf(cards)).toEqual([
      ["A", 0, 0, 4, 2],
      ["B", 4, 0, 4, 2],
      ["C", 0, 2, 8, 2],
      ["D", 0, 4, 12, 2],
      ["E", 0, 6, 4, 2],
    ]);
  });

  it("gives 3 rows only to a card with one line for each harvest", () => {
    const cards = [
      titled("A", { formula: HARVESTS }),
      titled("B", { formula: ONE_SEASON }),
      titled("C", { formula: { op: "add", args: [ONE_SEASON, ONE_SEASON] } }),
    ];
    expect(placesOf(cards).map((place) => place.at(-1))).toEqual([3, 2, 2]);
  });

  it("counts an omitted harvest as the current one, only where there is a harvest", () => {
    const cards = [
      titled("A", { formula: { metric: "inventory.stock", params: { product_id: IDS.corn } } }),
      titled("B", { formula: { metric: "finance.board_price", params: { product_id: IDS.corn } } }),
      titled("C", { formula: { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: IDS.soyPast } } }),
    ];
    expect(placesOf(cards).map((place) => place.at(-1))).toEqual([3, 2, 2]);
  });

  it("answers in reading order without empty rows, whatever the stored order", () => {
    const cards = [
      titled("A", { grid: { x: 0, y: 4, w: 4, h: 2 } }),
      titled("B", { grid: { x: 6, y: 0, w: 4, h: 2 } }),
      titled("C"),
      titled("D", { grid: { x: 0, y: 0, w: 6, h: 3 } }),
    ];
    expect(placesOf(cards)).toEqual([
      ["D", 0, 0, 6, 3],
      ["B", 6, 0, 4, 2],
      ["A", 0, 3, 4, 2],
      ["C", 0, 5, 4, 2],
    ]);
  });

  it.each([
    ["a chart", { ...anUnsupportedCard(1), kind: "chart" }, [8, 3]],
    ["a number with an unknown function", { ...titled("A"), formula: { fn: "median", args: [ONE_SEASON] } }, [4, 2]],
    ["a card of an unknown kind", anUnsupportedCard(1), [8, 2]],
  ])("places %s with the smallest size of its kind", (_, card, size) => {
    expect(placesOf([card as LayoutCard])[0].slice(3)).toEqual(size);
  });

  it("keeps the cells of a card that this version doesn't know", () => {
    const card = { ...anUnsupportedCard(9), grid: { x: 10, y: 1, w: 2, h: 11 } };
    expect(placesOf([titled("A"), card])).toEqual([
      ["Vendas por mês", 10, 0, 2, 11],
      ["A", 0, 11, 4, 2],
    ]);
  });
});

describe("firstSize", () => {
  it.each(Object.keys(CHART_DEFINITIONS) as ChartId[])("draws a new %s with the model of its preview", (chart) => {
    const card = aChartCard(chart);
    const size = firstSize(card);
    const isBars = CHART_DEFINITIONS[chart].shape === "bars";
    expect(size).toEqual({ w: 6, h: isBars ? 5 : 4 });
    expect(chartModel(size, card.ready)).toBe(isBars ? "bars" : "chart");
  });

  it("leaves a saved bar chart with the size it has", () => {
    const grid = { x: 0, y: 0, w: 6, h: 4 };
    expect(cardsInPlace([aChartCard("expenses_by_category", { grid })])[0]).toMatchObject(grid);
  });
});
