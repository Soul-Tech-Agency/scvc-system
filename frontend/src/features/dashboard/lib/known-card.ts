import type { Card, LayoutCard, MetricParam } from "../api/types";
import { FORMATS, OPERATIONS, SIZES, UNTITLED_CARD } from "./texts";

const CARD_FIELDS = ["id", "kind", "title", "width", "format", "formula"];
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

function isObject(value: unknown): value is Fields {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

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

export function cardTitle(card: LayoutCard): string {
  const title: unknown = card.title;
  return typeof title === "string" && title.trim() !== "" ? title : UNTITLED_CARD;
}
