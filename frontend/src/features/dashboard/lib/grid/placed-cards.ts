import type { Card, LayoutCard } from "../../api/types";
import { isKnownCard } from "../known-card";
import { isMetric } from "../leaves";
import { CURRENT_HARVEST } from "../rows";
import { placeCards, readingOrder, type CardKind, type PlacedCard } from "./geometry";

export function mayHaveLines({ formula }: Pick<Card, "formula">): boolean {
  if (!isMetric(formula)) return false;
  const { harvest, season } = formula.params ?? {};
  return harvest === CURRENT_HARVEST && season === undefined;
}

function kindOf(card: LayoutCard): CardKind {
  if (!isKnownCard(card)) return "unknown";
  return mayHaveLines(card) ? "harvests" : "number";
}

export type CardInPlace = PlacedCard & { card: LayoutCard };

export function cardsInPlace(cards: readonly LayoutCard[]): CardInPlace[] {
  const places = placeCards(cards.map((card) => ({ ...card, kind: kindOf(card) })));
  return readingOrder(cards.map((card, index) => ({ ...places[index], card })));
}
