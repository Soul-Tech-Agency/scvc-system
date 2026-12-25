import type { Card, LayoutCard } from "../../api/types";
import { isKnownCard } from "../known-card";
import { isKnownChartCard } from "../known-chart";
import { isMetric } from "../leaves";
import { metricParams } from "../metrics";
import { CURRENT_HARVEST } from "../rows";
import { placeCards, readingOrder, type CardKind, type PlacedCard } from "./geometry";

export function mayHaveLines({ formula }: Pick<Card, "formula">): boolean {
  if (!isMetric(formula)) return false;
  const { harvest = CURRENT_HARVEST, season, product_id } = formula.params ?? {};
  const readsHarvest = product_id !== undefined && metricParams(formula.metric).includes("harvest");
  return readsHarvest && harvest === CURRENT_HARVEST && season === undefined;
}

function kindOf(card: LayoutCard): CardKind {
  if (isKnownChartCard(card)) return "chart";
  if (!isKnownCard(card)) return "unknown";
  return mayHaveLines(card) ? "harvests" : "number";
}

export type CardInPlace = PlacedCard & { card: LayoutCard };

export function cardsInPlace(cards: readonly LayoutCard[]): CardInPlace[] {
  const places = placeCards(cards.map((card) => ({ ...card, kind: kindOf(card) })));
  return readingOrder(cards.map((card, index) => ({ ...places[index], card })));
}
