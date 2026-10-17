import {
  EMPTY_VALUE,
  MINUS_SIGN,
  TOO_LARGE_VALUE_TEXT,
  decimalString,
  isBeyondSafeInteger,
} from "@/lib/formatters";
import { splitDecimalText } from "@/lib/number-text";
import { MAX_RATE_HUNDREDTHS, rateHundredths } from "@/lib/percent";

export type QuantityUnit = "kg" | "L" | "sc" | "un";

export type QuantityBase = "kg";

export type QuantityOptions = {
  base?: QuantityBase;
};

export const GRAMS_PER_KG = 1_000;
export const MILLILITERS_PER_LITER = 1_000;
export const GRAMS_PER_SACA = 60_000;

export const UNIT_DECIMALS: Record<QuantityUnit, number> = {
  kg: 3,
  L: 3,
  sc: 2,
  un: 0,
};

const SMALLEST_PER_UNIT: Record<QuantityUnit, number> = {
  kg: GRAMS_PER_KG,
  L: MILLILITERS_PER_LITER,
  sc: GRAMS_PER_SACA,
  un: 1,
};

const NO_BREAK_SPACE = "\u00a0";

const upToThreeDecimals = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: 0,
  maximumFractionDigits: 3,
});
const twoDecimals = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});
const wholeNumber = new Intl.NumberFormat("pt-BR", {
  maximumFractionDigits: 0,
});

function assertInteger(value: number, what: string): void {
  if (!Number.isSafeInteger(value)) {
    throw new TypeError(`${what} must be an integer, got ${value}`);
  }
}

function assertBase(unit: QuantityUnit, base: QuantityBase | undefined): void {
  if (base === "kg" && unit !== "kg" && unit !== "sc") {
    throw new RangeError(`A quantity in kilograms can not be shown in ${unit}`);
  }
}

function toSmallest(amount: number, base: QuantityBase | undefined): number {
  return base === "kg" ? amount * GRAMS_PER_KG : amount;
}

export function isQuantityTooLarge(amount: number, { base }: QuantityOptions = {}): boolean {
  return isBeyondSafeInteger(amount) || isBeyondSafeInteger(toSmallest(amount, base));
}

export function gramsToSacaHundredths(grams: number): number {
  assertInteger(grams, "grams");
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
  if (unit === "un") {
    return wholeNumber.format(Math.abs(amount));
  }
  return upToThreeDecimals.format(decimalString(Math.abs(amount), 3));
}

export function formatQuantity(
  amount: number | null | undefined,
  unit: QuantityUnit,
  { base }: QuantityOptions = {},
): string {
  if (amount == null) return EMPTY_VALUE;
  assertBase(unit, base);
  if (isQuantityTooLarge(amount, { base })) return TOO_LARGE_VALUE_TEXT;
  assertInteger(amount, "amount");
  const smallest = toSmallest(amount, base);
  const number = formatNumber(smallest, unit);
  const isNegative =
    unit === "sc" ? gramsToSacaHundredths(smallest) < 0 : smallest < 0;
  return `${isNegative ? MINUS_SIGN : ""}${number}${NO_BREAK_SPACE}${unit}`;
}

export function inputDecimals(
  unit: QuantityUnit,
  { base }: QuantityOptions = {},
): number {
  return base === "kg" ? 0 : UNIT_DECIMALS[unit];
}

function inputFactor(unit: QuantityUnit, base: QuantityBase | undefined): number {
  return base === "kg" ? 1 : SMALLEST_PER_UNIT[unit];
}

export type QuantityParseResult =
  | { status: "empty" }
  | { status: "ok"; value: number }
  | { status: "too-many-decimals" }
  | { status: "too-large" }
  | { status: "invalid" };

export function parseQuantity(
  text: string,
  unit: QuantityUnit,
  { base }: QuantityOptions = {},
): QuantityParseResult {
  assertBase(unit, base);
  const trimmed = text.replace(/\s/g, "");
  if (trimmed === "") return { status: "empty" };
  if (!/^[\d.,]+$/.test(trimmed)) return { status: "invalid" };
  const parts = splitDecimalText(trimmed);
  if (!parts) return { status: "invalid" };
  const whole = parts.whole === "" ? "0" : parts.whole;
  const decimals = inputDecimals(unit, { base });
  if (parts.fraction.length > decimals) return { status: "too-many-decimals" };
  const factor = inputFactor(unit, base);
  const fractionUnits =
    decimals === 0 ? 0 : Number(parts.fraction.padEnd(decimals, "0"));
  const value =
    Number(whole) * factor + fractionUnits * (factor / 10 ** decimals);
  if (!Number.isSafeInteger(value)) return { status: "too-large" };
  return { status: "ok", value };
}

export function quantityInputText(
  amount: number | null | undefined,
  unit: QuantityUnit,
  { base }: QuantityOptions = {},
): string {
  if (amount == null) return "";
  assertInteger(amount, "amount");
  assertBase(unit, base);
  const decimals = inputDecimals(unit, { base });
  const factor = inputFactor(unit, base);
  const scaled =
    decimals === 0
      ? Math.round(amount / factor)
      : unit === "sc"
        ? gramsToSacaHundredths(amount)
        : Math.round((amount * 10 ** decimals) / factor);
  const text = decimalString(scaled, decimals).replace(".", ",");
  const trimmed =
    unit === "sc" || !text.includes(",")
      ? text
      : text.replace(/0+$/, "").replace(/,$/, "");
  return `${scaled < 0 ? "-" : ""}${trimmed}`;
}

export function quantityDecimalsMessage(
  unit: QuantityUnit,
  { base }: QuantityOptions = {},
): string {
  if (base === "kg") return "Use um número inteiro de quilos.";
  const decimals = UNIT_DECIMALS[unit];
  if (decimals === 0) return "Use um número inteiro.";
  return `Use até ${decimals} casas decimais.`;
}

export const QUANTITY_TOO_LARGE_MESSAGE = "Quantidade grande demais. Confira o número.";

export type ProductUnit = "kilogram" | "liter" | "unit";

export const PRODUCT_UNIT_SYMBOLS: Readonly<Record<ProductUnit, QuantityUnit>> = {
  kilogram: "kg",
  liter: "L",
  unit: "un",
};

export function isProductUnit(value: string): value is ProductUnit {
  return Object.hasOwn(PRODUCT_UNIT_SYMBOLS, value);
}

export function productUnitSymbol(unit: string | null | undefined): QuantityUnit | null {
  return unit && isProductUnit(unit) ? PRODUCT_UNIT_SYMBOLS[unit] : null;
}

const SMALLEST_PER_PRODUCT_UNIT: Readonly<Record<ProductUnit, number>> = {
  kilogram: GRAMS_PER_KG,
  liter: MILLILITERS_PER_LITER,
  unit: 1,
};

const BIG_ZERO = BigInt(0);
const BIG_ONE = BigInt(1);
const BIG_TWO = BigInt(2);

function divideHalfUp(numerator: bigint, denominator: bigint): bigint {
  const negative = numerator < BIG_ZERO !== denominator < BIG_ZERO;
  const top = numerator < BIG_ZERO ? -numerator : numerator;
  const bottom = denominator < BIG_ZERO ? -denominator : denominator;
  const quotient = top / bottom;
  const rounded = (top % bottom) * BIG_TWO >= bottom ? quotient + BIG_ONE : quotient;
  return negative ? -rounded : rounded;
}

export function costPerUnit(
  costCents: number | null | undefined,
  quantity: number | null | undefined,
  unit: ProductUnit,
): number | null {
  if (typeof costCents !== "number" || !Number.isSafeInteger(costCents) || costCents < 0) {
    return null;
  }
  if (typeof quantity !== "number" || !Number.isSafeInteger(quantity) || quantity <= 0) return null;
  const perUnit = divideHalfUp(
    BigInt(costCents) * BigInt(SMALLEST_PER_PRODUCT_UNIT[unit]),
    BigInt(quantity),
  );
  return Number(perUnit);
}

export function withholdingAmount(
  grossCents: number | null | undefined,
  rate: string | null | undefined,
): number | null {
  if (typeof grossCents !== "number" || !Number.isSafeInteger(grossCents) || grossCents < 0) {
    return null;
  }
  const hundredths = rateHundredths(rate);
  if (hundredths === null) return null;
  return Number(
    divideHalfUp(BigInt(grossCents) * BigInt(hundredths), BigInt(MAX_RATE_HUNDREDTHS)),
  );
}

export type WithholdingTotals = {
  amounts: number[];
  withheld: number;
  net: number;
};

export function withholdingTotals(
  grossCents: number | null | undefined,
  rates: readonly string[],
): WithholdingTotals | null {
  if (typeof grossCents !== "number" || !Number.isSafeInteger(grossCents) || grossCents < 0) {
    return null;
  }
  const amounts: number[] = [];
  for (const rate of rates) {
    const amount = withholdingAmount(grossCents, rate);
    if (amount === null) return null;
    amounts.push(amount);
  }
  const withheld = amounts.reduce((sum, amount) => sum + amount, 0);
  return { amounts, withheld, net: grossCents - withheld };
}
