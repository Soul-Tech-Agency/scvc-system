import type { Card, LayoutCard, MetricParam } from "../api/types";
import { COMPARISON_SYMBOLS, FUNCTIONS } from "./formula-text/functions";
import { isObject } from "./known-value";
import { FORMATS, OPERATIONS, SIZES, UNTITLED } from "./texts";

const CARD_FIELDS = ["id", "kind", "title", "width", "format", "formula", "grid", "model", "phone"];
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

export function hasOnly(value: Fields, names: readonly string[]): boolean {
  return Object.keys(value).every((name) => names.includes(name));
}

function isKnownComparison(part: unknown): boolean {
  return (
    isObject(part) &&
    hasOnly(part, ["cmp", "args"]) &&
    typeof part.cmp === "string" &&
    Object.hasOwn(COMPARISON_SYMBOLS, part.cmp) &&
    Array.isArray(part.args) &&
    part.args.length === 2 &&
    part.args.every(isKnownFormula)
  );
}

function isKnownFunction({ fn, args }: Fields): boolean {
  const info = FUNCTIONS.find((item) => item.fn === fn);
  if (!info || !Array.isArray(args)) return false;
  const hasItsArgs = info.repeats ? args.length >= info.args.length : args.length === info.args.length;
  return hasItsArgs && args.every((arg, index) => (fn === "if" && index === 0 ? isKnownComparison(arg) : isKnownFormula(arg)));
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
  if ("card" in formula) return hasOnly(formula, ["card"]) && typeof formula.card === "string";
  if ("fn" in formula) return hasOnly(formula, ["fn", "args"]) && isKnownFunction(formula);
  const { op, args } = formula;
  return (
    hasOnly(formula, ["op", "args"]) &&
    OPERATIONS.some((operation) => operation.value === op) &&
    Array.isArray(args) &&
    args.length >= 2 &&
    args.every(isKnownFormula)
  );
}

export function isKnownCard(card: LayoutCard): card is Card {
  const fields: Fields = card;
  return (
    hasOnly(fields, CARD_FIELDS) &&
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
