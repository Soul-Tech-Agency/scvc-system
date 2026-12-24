import type { CardValue, FigureUnit } from "../api/types";

const STATES: Record<CardValue["state"], true> = {
  ok: true,
  no_permission: true,
  unavailable: true,
  division_by_zero: true,
  too_large: true,
  no_current_harvest: true,
  failed: true,
};
const UNITS: Record<FigureUnit, true> = {
  brl: true,
  kg: true,
  sc: true,
  t: true,
  product_unit: true,
  count: true,
  brl_per_sc: true,
  brl_per_kg: true,
  brl_per_t: true,
  none: true,
};
const REASONS: Record<NonNullable<CardValue["reason"]>["code"], true> = {
  not_found: true,
  no_board_price: true,
  no_priced_purchase: true,
  no_priced_sale: true,
  not_served: true,
  source_failed: true,
  deadline: true,
};
const WARNINGS: Record<CardValue["warnings"][number]["code"], true> = { mixed_units: true };
const DECIMAL = /^-?\d+(\.\d+)?$/;

export type Fields = Record<string, unknown>;

export function isObject(value: unknown): value is Fields {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function hasOnly(value: Fields, names: readonly string[]): boolean {
  return Object.keys(value).every((name) => names.includes(name));
}

export function isOneOf(names: object, value: unknown): boolean {
  return typeof value === "string" && Object.hasOwn(names, value);
}

export function isListOf(value: unknown, isKnown: (item: unknown) => boolean): value is unknown[] {
  return Array.isArray(value) && value.every(isKnown);
}

export function isDecimal(value: unknown): boolean {
  return typeof value === "string" && DECIMAL.test(value);
}

const isUnit = (unit: unknown) => isOneOf(UNITS, unit);

function isHarvest(harvest: unknown): boolean {
  return isObject(harvest) && typeof harvest.id === "string" && typeof harvest.name === "string";
}

function isLine(line: unknown): boolean {
  return isObject(line) && isHarvest(line.harvest) && isUnit(line.unit) && isDecimal(line.value);
}

function isWarning(warning: unknown): boolean {
  return isObject(warning) && isOneOf(WARNINGS, warning.code) && isListOf(warning.units, isUnit);
}

function isReason(reason: unknown): boolean {
  return isObject(reason) && isOneOf(REASONS, reason.code);
}

export function isKnownEnvelope(answer: Fields): boolean {
  const { state, value, unit, lines, harvests, warnings, reason } = answer;
  return (
    isOneOf(STATES, state) &&
    isListOf(harvests, isHarvest) &&
    isListOf(warnings, isWarning) &&
    (lines === null || isListOf(lines, isLine)) &&
    (value === null || isDecimal(value)) &&
    (unit === null || isUnit(unit)) &&
    (reason === null || isReason(reason))
  );
}

export function isKnownValue(answer: CardValue): boolean {
  const { state, value, unit, lines }: Fields = answer;
  const hasLines = Array.isArray(lines) && lines.length > 0;
  return isKnownEnvelope(answer) && (state !== "ok" || (value !== null && unit !== null) || hasLines);
}
