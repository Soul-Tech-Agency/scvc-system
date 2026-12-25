import type { ChartNames } from "../api/chart-types";
import type { ChartRequest } from "../api/dashboard";
import type { Card, Catalog, DashboardValues, LayoutCard } from "../api/types";
import type { CardInPlace } from "./grid/placed-cards";
import { isKnownCard } from "./known-card";
import { isKnownChartCard, isSameChart } from "./known-chart";
import { hasPastValues, isHistoryModel, numberModel, readsOnlyPastFigures, showsHistory } from "./number-model";
import { reachedFrom } from "./references";

function requestOf(cardId: string, content: unknown, isHistory: boolean): ChartRequest {
  return { key: JSON.stringify([cardId, content]), cardId, content, isHistory };
}

function contentOf(card: Card, cards: readonly LayoutCard[]): string {
  return JSON.stringify([card, ...reachedFrom(card.formula, cards)].map(({ id, format, formula }) => [id, format, formula]));
}

function isStored(card: LayoutCard, cards: readonly LayoutCard[], stored: readonly LayoutCard[]): boolean {
  const before = stored.find(({ id }) => id === card.id);
  if (!before) return false;
  if (isKnownCard(card)) return isKnownCard(before) && contentOf(card, cards) === contentOf(before, stored);
  return isSameChart(before, card);
}

export function chartRequests(
  placed: readonly CardInPlace[],
  stored: readonly LayoutCard[],
  values: DashboardValues | undefined,
  catalog: Catalog | undefined,
): ChartRequest[] {
  const cards = placed.map(({ card }) => card);
  return placed.flatMap(({ card, w, h }) => {
    const isAsStored = isStored(card, cards, stored);
    if (isKnownChartCard(card)) {
      if (isAsStored) return [requestOf(card.id, card.ready, false)];
      return [{ ...requestOf(card.id, ["preview", card.ready], false), preview: card.ready }];
    }
    if (!isKnownCard(card) || !isAsStored) return [];
    const model = numberModel({ w, h }, hasPastValues(card, catalog, cards), card.model);
    const value = values?.cards.find((item) => item.id === card.id) ?? null;
    if (!showsHistory(model, value)) return [];
    const used = reachedFrom(card.formula, cards).map(({ formula }) => formula);
    return [requestOf(card.id, [card.formula, ...used], true)];
  });
}

export function needsNames({ card, w, h }: CardInPlace, cards: readonly LayoutCard[]): boolean {
  if (isKnownChartCard(card)) return Boolean(card.ready.options.account_id ?? card.ready.options.category_id);
  return isKnownCard(card) && isHistoryModel(numberModel({ w, h }, readsOnlyPastFigures(card, cards), card.model));
}

export function chartNames(card: LayoutCard, catalog: Catalog | undefined): ChartNames {
  if (!isKnownChartCard(card)) return {};
  const { account_id: accountId, category_id: categoryId } = card.ready.options;
  return {
    account: catalog?.accounts.find(({ id }) => id === accountId)?.name,
    categoryKind: catalog?.categories.find(({ id }) => id === categoryId)?.kind,
  };
}
