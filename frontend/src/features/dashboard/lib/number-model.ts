import type { Card, CardValue, Catalog, Formula, LayoutCard, MetricLeaf } from "../api/types";
import type { Size } from "./grid/geometry";
import { isKnownValue } from "./known-value";
import { answersByHarvest, isCardLeaf, isMetric, leavesOf } from "./leaves";
import { catalogMetric } from "./metrics";
import { reachedFrom } from "./references";

export type ModelSize<Model> = Size & { model: Model };
export type NumberModel = "number" | "number_details" | "number_comparison" | "number_chart";

const WITH_PAST_VALUES: readonly string[] = ["finance.account_balance", "inventory.stock", "finance.board_price"];

export const HISTORY_MONTHS = 6;
export const LAST_MONTH = HISTORY_MONTHS - 2;

function hasDatedRecords({ metric, params }: MetricLeaf): boolean {
  return WITH_PAST_VALUES.includes(metric) && params?.owner !== "third_parties";
}

function allLeaves(formula: Formula, cards: readonly LayoutCard[]) {
  return [{ formula }, ...reachedFrom(formula, cards)].flatMap((card) => leavesOf(card.formula));
}

export function readsOnlyPastFigures(card: Pick<Card, "formula" | "format">, cards: readonly LayoutCard[] = []): boolean {
  if (card.format === "percent") return false;
  const used = reachedFrom(card.formula, cards);
  const leaves = allLeaves(card.formula, cards);
  return (
    leaves.some(isMetric) &&
    leaves.every((leaf) => {
      if (isCardLeaf(leaf)) return used.some(({ id }) => id === leaf.card);
      return !isMetric(leaf) || hasDatedRecords(leaf);
    })
  );
}

export function hasPastValues(
  card: Pick<Card, "formula" | "format">,
  catalog: Catalog | undefined,
  cards: readonly LayoutCard[] = [],
): boolean {
  return (
    readsOnlyPastFigures(card, cards) &&
    allLeaves(card.formula, cards)
      .filter(isMetric)
      .every((leaf) => !answersByHarvest(leaf, catalog) && catalogMetric(catalog, leaf.metric)?.reads.includes("month_end"))
  );
}

export function numberModelSizes(hasHistory: boolean): ModelSize<NumberModel>[] {
  return [
    ...(hasHistory
      ? [
          { model: "number_chart", w: 6, h: 4 } as const,
          { model: "number_comparison", w: 4, h: 3 } as const,
        ]
      : []),
    { model: "number_details", w: 4, h: 2 },
    { model: "number", w: 3, h: 2 },
  ];
}

export function numberModels({ w, h }: Size, hasHistory: boolean): NumberModel[] {
  const models = numberModelSizes(hasHistory).filter((least) => w >= least.w && h >= least.h);
  return models.length > 0 ? models.map(({ model }) => model) : ["number"];
}

export function numberModel(size: Size, hasHistory: boolean, chosen?: string): NumberModel {
  const models = numberModels(size, hasHistory);
  return models.find((model) => model === chosen) ?? models[0];
}

export function isHistoryModel(model: NumberModel | null): model is "number_comparison" | "number_chart" {
  return model === "number_comparison" || model === "number_chart";
}

export function showsHistory(model: NumberModel | null, value: CardValue | null): model is "number_comparison" | "number_chart" {
  return isHistoryModel(model) && value?.state === "ok" && isKnownValue(value) && value.value !== null;
}
