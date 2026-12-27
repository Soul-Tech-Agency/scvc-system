import type { Card, LayoutCard } from "../../api/types";
import { CHART_DEFINITIONS } from "../chart-model";
import { isKnownCard } from "../known-card";
import { isKnownChartCard } from "../known-chart";
import { isMetric } from "../leaves";
import { metricParams } from "../metrics";
import { CURRENT_HARVEST } from "../rows";
import { closeEmptyRows, phoneOrder, placeCards, readingOrder, type CardKind, type PlacedCard, type Size } from "./geometry";

const NEW_CHARTS: Record<"columns" | "bars", Size> = { columns: { w: 6, h: 4 }, bars: { w: 6, h: 5 } };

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
  if (isKnownChartCard(card)) return NEW_CHARTS[CHART_DEFINITIONS[card.ready.chart].shape];
  const [{ w, h }] = placeCards([{ id: card.id, kind: kindOf(card), width: card.width }]);
  return { w, h };
}

export type CardInPlace = PlacedCard & { card: LayoutCard };

export function cardsInPlace(cards: readonly LayoutCard[]): CardInPlace[] {
  const places = closeEmptyRows(placeCards(cards.map((card) => ({ ...card, kind: kindOf(card) }))));
  return readingOrder(cards.map((card, index) => ({ ...places[index], card })));
}

export function phoneIds(places: readonly PlacedCard[], cards: readonly LayoutCard[]): string[] {
  const ranked = places.map((place) => ({ ...place, phone: cards.find(({ id }) => id === place.id)?.phone }));
  return phoneOrder(ranked).map(({ id }) => id);
}

export function inPhoneOrder(placed: readonly CardInPlace[]): CardInPlace[] {
  const ids = phoneIds(placed, placed.map(({ card }) => card));
  return [...placed].sort((one, other) => ids.indexOf(one.id) - ids.indexOf(other.id));
}
