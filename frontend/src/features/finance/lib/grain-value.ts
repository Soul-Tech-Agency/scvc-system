import { GRAMS_PER_SACA } from "@/lib/units";

const ZERO = BigInt(0);
const TWO = BigInt(2);
const SACA = BigInt(GRAMS_PER_SACA);

export function valueOf(grams: number, centsPerSack: number): number {
  const product = BigInt(grams) * BigInt(centsPerSack);
  const negative = product < ZERO;
  const absolute = negative ? -product : product;
  const quotient = absolute / SACA;
  const rounded = (absolute % SACA) * TWO >= SACA ? quotient + BigInt(1) : quotient;
  return Number(negative ? -rounded : rounded);
}

export function smallerOf(...values: readonly number[]): number {
  return values.reduce((smallest, value) => (value < smallest ? value : smallest));
}
