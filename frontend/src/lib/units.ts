import {
  EMPTY_VALUE,
  MINUS_SIGN,
  TOO_LARGE_VALUE_TEXT,
  decimalString,
  isBeyondSafeInteger,
} from "@/lib/formatters";
import { formatDecimalString, parseDecimalText, splitDecimalText } from "@/lib/number-text";
import { MAX_RATE_HUNDREDTHS, rateHundredths } from "@/lib/percent";

export type QuantityUnit = "kg" | "L" | "sc" | "un";

export type MeasureUnit = QuantityUnit | "ml" | "g";

export type QuantityBase = "kg";

export type QuantityOptions = {
  base?: QuantityBase;
};

export const GRAMS_PER_KG = 1_000;
export const MILLILITERS_PER_LITER = 1_000;
export const GRAMS_PER_SACA = 60_000;

export const UNIT_DECIMALS: Record<MeasureUnit, number> = {
  kg: 3,
  L: 3,
  sc: 2,
  un: 0,
  ml: 0,
  g: 0,
};

const SMALLEST_PER_UNIT: Record<MeasureUnit, number> = {
  kg: GRAMS_PER_KG,
  L: MILLILITERS_PER_LITER,
  sc: GRAMS_PER_SACA,
  un: 1,
  ml: 1,
  g: 1,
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

function assertBase(unit: MeasureUnit, base: QuantityBase | undefined): void {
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

function formatNumber(amount: number, unit: MeasureUnit): string {
  if (unit === "sc") {
    return twoDecimals.format(
      decimalString(Math.abs(gramsToSacaHundredths(amount)), 2),
    );
  }
  if (UNIT_DECIMALS[unit] === 0) {
    return wholeNumber.format(Math.abs(amount));
  }
  return upToThreeDecimals.format(decimalString(Math.abs(amount), 3));
}

export function formatQuantity(
  amount: number | null | undefined,
  unit: MeasureUnit,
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
  unit: MeasureUnit,
  { base }: QuantityOptions = {},
): number {
  return base === "kg" ? 0 : UNIT_DECIMALS[unit];
}

function inputFactor(unit: MeasureUnit, base: QuantityBase | undefined): number {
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
  unit: MeasureUnit,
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
  unit: MeasureUnit,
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
  unit: MeasureUnit,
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

export type DoseUnit = Extract<MeasureUnit, "ml" | "L" | "g" | "kg" | "un">;

const DOSE_UNITS: Readonly<Record<ProductUnit, readonly DoseUnit[]>> = {
  liter: ["ml", "L"],
  kilogram: ["g", "kg"],
  unit: ["un"],
};

const SMALL_DOSE_CATEGORIES: ReadonlySet<string> = new Set(["agrochemical", "biological"]);

export function doseUnits(productUnit: ProductUnit): readonly DoseUnit[] {
  return DOSE_UNITS[productUnit];
}

export function defaultDoseUnit(productUnit: ProductUnit, category: string | null | undefined): DoseUnit {
  const [small, large] = DOSE_UNITS[productUnit];
  if (large === undefined) return small;
  return category && SMALL_DOSE_CATEGORIES.has(category) ? small : large;
}

export type AreaUnit = "hectare" | "alqueire_paulista" | "alqueire_mineiro";

export type AreaUnitInfo = {
  m2: number;
  symbol: string;
  name: string;
  nickname: string | null;
  description: string;
  decimals: number;
};

export const AREA_UNITS: Readonly<Record<AreaUnit, AreaUnitInfo>> = {
  hectare: {
    m2: 10_000,
    symbol: "ha",
    name: "hectare",
    nickname: null,
    description: "hectare",
    decimals: 4,
  },
  alqueire_paulista: {
    m2: 24_200,
    symbol: "alq. paulista",
    name: "alqueire paulista",
    nickname: "alqueirinho",
    description: "alqueire paulista, o alqueirinho (2,42 ha)",
    decimals: 2,
  },
  alqueire_mineiro: {
    m2: 48_400,
    symbol: "alq. mineiro",
    name: "alqueire mineiro",
    nickname: "alqueirão",
    description: "alqueire mineiro, o alqueirão (4,84 ha)",
    decimals: 2,
  },
};

export const AREA_UNIT_ORDER: readonly AreaUnit[] = ["hectare", "alqueire_paulista", "alqueire_mineiro"];

export const DEFAULT_AREA_UNIT: AreaUnit = "alqueire_paulista";

export const AREA_MESSAGES = {
  required: "Informe a área.",
  positive: "A área deve ser maior que zero.",
  hectareDecimals: "Use até 4 casas decimais em hectares.",
  alqueireDecimals: "Use até 2 casas decimais em alqueires.",
  tooLarge: "Área grande demais. Confira o número.",
};

export function isAreaUnit(value: string): value is AreaUnit {
  return Object.hasOwn(AREA_UNITS, value);
}

export function areaDecimalsMessage(unit: AreaUnit): string {
  return unit === "hectare" ? AREA_MESSAGES.hectareDecimals : AREA_MESSAGES.alqueireDecimals;
}

export type AreaParseResult =
  | { status: "empty" }
  | { status: "ok"; value: number }
  | { status: "too-many-decimals" }
  | { status: "too-large" }
  | { status: "invalid" };

const MAX_SAFE = BigInt(Number.MAX_SAFE_INTEGER);

export function areaToM2(text: string, unit: AreaUnit): AreaParseResult {
  const trimmed = text.replace(/\s/g, "");
  if (trimmed === "") return { status: "empty" };
  if (!/^[\d.,]+$/.test(trimmed)) return { status: "invalid" };
  const parts = splitDecimalText(trimmed);
  if (!parts || (parts.whole === "" && parts.fraction === "")) return { status: "invalid" };
  const { m2, decimals } = AREA_UNITS[unit];
  if (parts.fraction.length > decimals) return { status: "too-many-decimals" };
  const scale = BigInt(10 ** decimals);
  const scaled =
    BigInt(parts.whole || "0") * scale + BigInt(parts.fraction.padEnd(decimals, "0") || "0");
  const value = (scaled * BigInt(m2)) / scale;
  if (value > MAX_SAFE) return { status: "too-large" };
  return { status: "ok", value: Number(value) };
}

function trimFraction(text: string): string {
  return text.includes(".") ? text.replace(/0+$/, "").replace(/\.$/, "") : text;
}

export function m2ToArea(m2: number, unit: AreaUnit): string {
  assertInteger(m2, "m2");
  const { m2: perUnit, decimals } = AREA_UNITS[unit];
  const scaled = divideHalfUp(BigInt(m2) * BigInt(10 ** decimals), BigInt(perUnit));
  return trimFraction(decimalString(Number(scaled), decimals)).replace(".", ",");
}

export function initialAreaUnit(m2: number | null | undefined): AreaUnit {
  if (m2 == null || m2 === 0) return DEFAULT_AREA_UNIT;
  return m2 % (AREA_UNITS.alqueire_paulista.m2 / 100) === 0 ? "alqueire_paulista" : "hectare";
}

export function areaHundredths(m2: number, unit: AreaUnit): number {
  assertInteger(m2, "m2");
  return Number(divideHalfUp(BigInt(m2) * BigInt(100), BigInt(AREA_UNITS[unit].m2)));
}

export function formatArea(m2: number | null | undefined, unit: AreaUnit): string {
  if (m2 == null) return EMPTY_VALUE;
  if (isBeyondSafeInteger(m2)) return TOO_LARGE_VALUE_TEXT;
  const hundredths = areaHundredths(m2, unit);
  const number = twoDecimals.format(decimalString(Math.abs(hundredths), 2));
  return `${hundredths < 0 ? MINUS_SIGN : ""}${number}${NO_BREAK_SPACE}${AREA_UNITS[unit].symbol}`;
}

export function formatAreaAll(m2: number | null | undefined): string {
  if (m2 == null) return EMPTY_VALUE;
  return AREA_UNIT_ORDER.map((unit) => formatArea(m2, unit)).join(" · ");
}

function roundedRatio(numerator: bigint, denominator: bigint): number | null {
  if (denominator === BIG_ZERO) return null;
  const value = divideHalfUp(numerator, denominator);
  return value > MAX_SAFE || value < -MAX_SAFE ? null : Number(value);
}

function isPositiveInteger(value: number | null | undefined): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value > 0;
}

export function suggestedQuantity(
  dose: number | null | undefined,
  appliedM2: number | null | undefined,
  doseAreaUnit: AreaUnit,
): number | null {
  if (!isPositiveInteger(dose) || !isPositiveInteger(appliedM2)) return null;
  return roundedRatio(BigInt(dose) * BigInt(appliedM2), BigInt(AREA_UNITS[doseAreaUnit].m2));
}

export function dosePerPump(
  dose: number | null | undefined,
  areaPerPumpM2: number | null | undefined,
  doseAreaUnit: AreaUnit,
): number | null {
  return suggestedQuantity(dose, areaPerPumpM2, doseAreaUnit);
}

export function pumps(
  appliedM2: number | null | undefined,
  areaPerPumpM2: number | null | undefined,
): number | null {
  if (!isPositiveInteger(appliedM2) || !isPositiveInteger(areaPerPumpM2)) return null;
  return roundedRatio(BigInt(appliedM2) * BigInt(100), BigInt(areaPerPumpM2));
}

export function sacksPerArea(
  finalGrams: number | null | undefined,
  plantedM2: number | null | undefined,
  unit: AreaUnit,
): number | null {
  if (typeof finalGrams !== "number" || !Number.isSafeInteger(finalGrams) || finalGrams < 0) {
    return null;
  }
  if (!isPositiveInteger(plantedM2)) return null;
  return roundedRatio(
    BigInt(finalGrams) * BigInt(100) * BigInt(AREA_UNITS[unit].m2),
    BigInt(GRAMS_PER_SACA) * BigInt(plantedM2),
  );
}

export function formatHundredths(hundredths: number | null | undefined): string {
  if (hundredths == null) return EMPTY_VALUE;
  assertInteger(hundredths, "hundredths");
  const number = twoDecimals.format(decimalString(Math.abs(hundredths), 2));
  return `${hundredths < 0 ? MINUS_SIGN : ""}${number}`;
}

export function formatDose(
  amount: number | null | undefined,
  productUnit: ProductUnit,
  areaUnit?: AreaUnit,
): string {
  if (amount == null) return EMPTY_VALUE;
  const [small, large] = DOSE_UNITS[productUnit];
  const unit = large !== undefined && Math.abs(amount) >= SMALLEST_PER_UNIT[large] ? large : small;
  const text = formatQuantity(amount, unit);
  return areaUnit ? `${text} por ${AREA_UNITS[areaUnit].symbol}` : text;
}

export type KgDecimalParseResult =
  | { status: "empty" }
  | { status: "ok"; value: `${number}` }
  | { status: "too-many-decimals" }
  | { status: "too-large" }
  | { status: "invalid" };

export const KG_DECIMALS = 3;

export function kgDecimalToGrams(value: number | string | null | undefined): number | null {
  if (value == null) return null;
  if (typeof value === "number") {
    if (!Number.isSafeInteger(value)) return null;
    const grams = value * GRAMS_PER_KG;
    return Number.isSafeInteger(grams) ? grams : null;
  }
  const match = /^(-?)(\d+)(?:\.(\d{1,3}))?$/.exec(value.trim());
  if (!match) return null;
  const [, sign, whole, fraction = ""] = match;
  const grams = BigInt(whole) * BigInt(GRAMS_PER_KG) + BigInt(fraction.padEnd(KG_DECIMALS, "0"));
  if (grams > MAX_SAFE) return null;
  return sign === "-" ? -Number(grams) : Number(grams);
}

export function parseKgDecimal(text: string): KgDecimalParseResult {
  const result = parseDecimalText(text, KG_DECIMALS);
  if (result.status !== "ok") return result;
  return kgDecimalToGrams(result.value) === null ? { status: "too-large" } : result;
}

export function formatWeightKg(value: number | string | null | undefined): string {
  if (value == null) return EMPTY_VALUE;
  const grams = kgDecimalToGrams(value);
  if (grams === null) return TOO_LARGE_VALUE_TEXT;
  return formatQuantity(grams, "kg");
}

export type DecimalQuantityUnitOption = { value: string; label: string };

export const DECIMAL_QUANTITY_DECIMALS = 3;

export const DECIMAL_QUANTITY_MESSAGES = {
  required: "Informe uma quantidade maior que zero.",
  decimals: "Use no máximo 3 casas decimais.",
  unit: "Escolha a unidade.",
};

export function formatDecimalQuantity(
  quantity: string | null | undefined,
  unitName: string | null | undefined,
): string {
  if (quantity == null || quantity === "") return EMPTY_VALUE;
  const number = formatDecimalString(quantity, { maxDecimals: DECIMAL_QUANTITY_DECIMALS });
  return unitName ? `${number}${NO_BREAK_SPACE}${unitName}` : number;
}
