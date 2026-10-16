import { GRAMS_PER_KG, MILLILITERS_PER_LITER, type QuantityUnit } from "@/lib/units";

const SMALLEST_PER_UNIT: Readonly<Record<QuantityUnit, number>> = {
  kg: GRAMS_PER_KG,
  L: MILLILITERS_PER_LITER,
  sc: 60_000,
  un: 1,
};

export function unitCost(cost: number | null, quantity: number | null, unit: QuantityUnit): number | null {
  if (cost === null || quantity === null || !Number.isSafeInteger(cost) || cost < 0) return null;
  if (!Number.isSafeInteger(quantity) || quantity <= 0) return null;
  const top = BigInt(cost) * BigInt(SMALLEST_PER_UNIT[unit]);
  const bottom = BigInt(quantity);
  const quotient = top / bottom;
  const rounded = (top % bottom) * BigInt(2) >= bottom ? quotient + BigInt(1) : quotient;
  return Number(rounded);
}
