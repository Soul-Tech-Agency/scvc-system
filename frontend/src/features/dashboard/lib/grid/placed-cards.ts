import type { Card, LayoutCard } from "../../api/types";
import { isKnownCard } from "../known-card";
import { isMetric } from "../leaves";
import { metricParams } from "../metrics";
import { CURRENT_HARVEST } from "../rows";
import { closeEmptyRows, placeCards, readingOrder, type CardKind, type PlacedCard, type Size } from "./geometry";

export function mayHaveLines({ formula }: Pick<Card, "formula">): boolean {
  if (!isMetric(formula)) return false;
  const { harvest = CURRENT_HARVEST, season, product_id } = formula.params ?? {};
  const readsHarvest = product_id !== undefined && metricParams(formula.metric).includes("harvest");
  return readsHarvest && harvest === CURRENT_HARVEST && season === undefined;
}

export function kindOf(card: LayoutCard): CardKind {
  const kind: string = card.kind;
  if (isKnownCard(card)) return mayHaveLines(card) ? "harvests" : "number";
  return kind === "chart" || kind === "number" ? kind : "unknown";
}

export function firstSize(card: LayoutCard): Size {
  const [{ w, h }] = placeCards([{ id: card.id, kind: kindOf(card), width: card.width }]);
  return { w, h };
}

export type CardInPlace = PlacedCard & { card: LayoutCard };

export function cardsInPlace(cards: readonly LayoutCard[]): CardInPlace[] {
  const places = closeEmptyRows(placeCards(cards.map((card) => ({ ...card, kind: kindOf(card) }))));
  return readingOrder(cards.map((card, index) => ({ ...places[index], card })));
}
