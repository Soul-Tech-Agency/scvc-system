import { GRAMS_PER_KG, MILLILITERS_PER_LITER, type ProductUnit } from "@/lib/units";

const SMALLEST_PER_UNIT: Readonly<Record<ProductUnit, number>> = {
  kilogram: GRAMS_PER_KG,
  liter: MILLILITERS_PER_LITER,
  unit: 1,
};

const ZERO = BigInt(0);
const ONE = BigInt(1);
const TWO = BigInt(2);

function divideHalfUp(numerator: bigint, denominator: bigint): bigint {
  const negative = numerator < ZERO !== denominator < ZERO;
  const top = numerator < ZERO ? -numerator : numerator;
  const bottom = denominator < ZERO ? -denominator : denominator;
  const quotient = top / bottom;
  const rounded = (top % bottom) * TWO >= bottom ? quotient + ONE : quotient;
  return negative ? -rounded : rounded;
}

function isPositiveInteger(value: number | null | undefined): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value > 0;
}

export function costPerUnit(
  costCents: number | null | undefined,
  quantity: number | null | undefined,
  unit: ProductUnit,
): number | null {
  if (typeof costCents !== "number" || !Number.isSafeInteger(costCents) || costCents < 0) {
    return null;
  }
  if (!isPositiveInteger(quantity)) return null;
  const perUnit = divideHalfUp(
    BigInt(costCents) * BigInt(SMALLEST_PER_UNIT[unit]),
    BigInt(quantity),
  );
  return Number(perUnit);
}

export function estimatedCost(
  balance: { quantity: number; value: number } | null | undefined,
  moved: number | null | undefined,
): number | null {
  if (!balance || !isPositiveInteger(moved) || balance.quantity <= 0) return null;
  return Number(divideHalfUp(BigInt(balance.value) * BigInt(moved), BigInt(balance.quantity)));
}

type DatedHarvest = { id: string; starts_on: string; ends_on: string };

export function isInProgress(harvest: Omit<DatedHarvest, "id">, day: string): boolean {
  return harvest.starts_on <= day && day <= harvest.ends_on;
}

export function harvestForEntry(
  harvests: readonly DatedHarvest[],
  day: string,
): string | null {
  return harvests.find((harvest) => isInProgress(harvest, day))?.id ?? null;
}

export function harvestForExit(
  harvests: readonly DatedHarvest[],
  available: (harvestId: string | null) => number,
  day: string,
  quantity: number | null,
): string | null {
  const needed = isPositiveInteger(quantity) ? quantity : 1;
  const candidates = harvests
    .filter((harvest) => harvest.starts_on <= day)
    .sort((a, b) => (a.starts_on < b.starts_on ? 1 : a.starts_on > b.starts_on ? -1 : 0));
  return candidates.find((harvest) => available(harvest.id) >= needed)?.id ?? null;
}

function documentRoot(document: string): string | null {
  const normalized = document.replace(/[^0-9A-Za-z]/g, "").toUpperCase();
  if (normalized.length === 11) return normalized;
  if (normalized.length === 14) return normalized.slice(0, 8);
  return null;
}

export function sameOwner(a: string, b: string): boolean {
  const rootA = documentRoot(a);
  return rootA !== null && rootA === documentRoot(b);
}

export function suggestedName(label: string): string {
  const cut = label.indexOf(" (");
  return cut === -1 ? label : label.slice(0, cut);
}

export function harvestNameSuggestion(
  cropLabel: string,
  startsOn: string,
  endsOn: string,
): string {
  const crop = suggestedName(cropLabel);
  const startYear = startsOn.slice(0, 4);
  const endYear = endsOn.slice(0, 4);
  return startYear === endYear ? `${crop} ${startYear}` : `${crop} ${startYear}/${endYear.slice(2)}`;
}
