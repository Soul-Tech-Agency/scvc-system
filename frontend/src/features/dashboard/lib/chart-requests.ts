import type { ChartNames } from "../api/chart-types";
import type { ChartRequest } from "../api/dashboard";
import type { Catalog, DashboardValues, LayoutCard } from "../api/types";
import type { CardInPlace } from "./grid/placed-cards";
import { isKnownCard } from "./known-card";
import { isKnownChartCard } from "./known-chart";
import { hasPastValues, isHistoryModel, numberModel, readsOnlyPastFigures, showsHistory } from "./number-model";
import { reachedFrom } from "./references";

function requestOf(cardId: string, content: unknown, isHistory: boolean): ChartRequest {
  return { key: JSON.stringify([cardId, content]), cardId, content, isHistory };
}

export function chartRequests(
  placed: readonly CardInPlace[],
  values: DashboardValues | undefined,
  catalog: Catalog | undefined,
): ChartRequest[] {
  const cards = placed.map(({ card }) => card);
  return placed.flatMap(({ card, w, h }) => {
    if (isKnownChartCard(card)) return [requestOf(card.id, card.ready, false)];
    if (!isKnownCard(card)) return [];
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
