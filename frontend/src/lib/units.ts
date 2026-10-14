import { EMPTY_VALUE, MINUS_SIGN, decimalString } from "@/lib/formatters";

export type QuantityUnit = "kg" | "L" | "sc";

export const GRAMS_PER_KG = 1_000;
export const MILLILITERS_PER_LITER = 1_000;
export const GRAMS_PER_SACA = 60_000;

export const UNIT_DECIMALS: Record<QuantityUnit, number> = {
  kg: 3,
  L: 3,
  sc: 2,
};

const NO_BREAK_SPACE = " ";

const upToThreeDecimals = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: 0,
  maximumFractionDigits: 3,
});
const twoDecimals = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

export function gramsToSacaHundredths(grams: number): number {
  if (!Number.isSafeInteger(grams)) {
    throw new TypeError(`grams must be an integer, got ${grams}`);
  }
  const scaled = Math.abs(grams) * 100;
  const quotient = Math.floor(scaled / GRAMS_PER_SACA);
  const remainder = scaled % GRAMS_PER_SACA;
  const rounded = remainder * 2 >= GRAMS_PER_SACA ? quotient + 1 : quotient;
  return grams < 0 ? -rounded : rounded;
}

function formatNumber(amount: number, unit: QuantityUnit): string {
  if (unit === "sc") {
    return twoDecimals.format(
      decimalString(Math.abs(gramsToSacaHundredths(amount)), 2),
    );
  }
  return upToThreeDecimals.format(decimalString(Math.abs(amount), 3));
}

export function formatQuantity(
  amount: number | null | undefined,
  unit: QuantityUnit,
): string {
  if (amount == null) return EMPTY_VALUE;
  const number = formatNumber(amount, unit);
  const isNegative =
    unit === "sc" ? gramsToSacaHundredths(amount) < 0 : amount < 0;
  return `${isNegative ? MINUS_SIGN : ""}${number}${NO_BREAK_SPACE}${unit}`;
}
