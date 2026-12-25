import type { LayoutCard, MetricParam, PlainCard } from "../api/types";
import { isObject } from "./known-value";
import { FORMATS, OPERATIONS, SIZES, UNTITLED } from "./texts";

const CARD_FIELDS = ["id", "kind", "title", "width", "format", "formula", "grid", "model", "phone"];
const LATER_FIELDS = ["grid", "model", "phone"];
const PARAMS: Record<MetricParam, true> = {
  account_id: true,
  due_until: true,
  product_id: true,
  harvest: true,
  season: true,
  owner: true,
  unit: true,
};

type Fields = Record<string, unknown>;

function hasOnly(value: Fields, names: readonly string[]): boolean {
  return Object.keys(value).every((name) => names.includes(name));
}

function isKnownFormula(formula: unknown): boolean {
  if (!isObject(formula)) return false;
  if ("metric" in formula) {
    const { metric, params = {} } = formula;
    return (
      hasOnly(formula, ["metric", "params"]) &&
      typeof metric === "string" &&
      isObject(params) &&
      hasOnly(params, Object.keys(PARAMS)) &&
      Object.values(params).every((value) => typeof value === "string")
    );
  }
  if ("const" in formula) return hasOnly(formula, ["const"]) && typeof formula.const === "string";
  const { op, args } = formula;
  return (
    hasOnly(formula, ["op", "args"]) &&
    OPERATIONS.some((operation) => operation.value === op) &&
    Array.isArray(args) &&
    args.length >= 2 &&
    args.every(isKnownFormula)
  );
}

export function isKnownCard(card: LayoutCard): card is PlainCard {
  const fields: Fields = card;
  return (
    hasOnly(fields, [...CARD_FIELDS, ...LATER_FIELDS]) &&
    fields.kind === "number" &&
    typeof fields.title === "string" &&
    SIZES.some((size) => size.value === String(fields.width)) &&
    FORMATS.some((format) => format.value === fields.format) &&
    isKnownFormula(fields.formula)
  );
}

function isUntitled(card: LayoutCard): boolean {
  const title: unknown = card.title;
  return typeof title !== "string" || title.trim() === "";
}

export function cardName(card: LayoutCard, cards: readonly LayoutCard[]): string {
  if (!isUntitled(card)) return card.title ?? "";
  const isAlone = cards.filter(isUntitled).length < 2;
  return isAlone ? UNTITLED.name : UNTITLED.at(cards.findIndex((item) => item.id === card.id) + 1);
}

export function cardTitle(card: LayoutCard, cards: readonly LayoutCard[] = []): string {
  const name = cardName(card, cards);
  return isUntitled(card) ? UNTITLED.title(name) : name;
}
