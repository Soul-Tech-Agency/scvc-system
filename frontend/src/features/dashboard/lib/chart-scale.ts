import { MINUS_SIGN } from "@/lib/formatters";

import type { FigureStyle } from "../api/chart-types";

const STEPS = [1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10];
const SMALLEST_SIDE = 1 / 8;
const TOLERANCE = 1e-9;
const SPACE = "\u00a0";
const SCALES = [
  { from: 1e9, word: "bi" },
  { from: 1e6, word: "mi" },
  { from: 1e3, word: "mil" },
];

const short = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });
const fraction = new Intl.NumberFormat("pt-BR", { maximumSignificantDigits: 2 });

export const MONEY: FigureStyle = { unit: "brl", format: "auto" };

export type Scale = { high: number; low: number; range: number };

function roundUp(value: number): number {
  if (value <= 0) return 0;
  const power = 10 ** Math.floor(Math.log10(value));
  return power * (STEPS.find((step) => step * power >= value * (1 - TOLERANCE)) ?? 10);
}

export function rangeOf(values: readonly (number | null)[]): Omit<Scale, "range"> {
  const known = values.filter((value) => value !== null);
  const above = Math.max(0, ...known);
  const below = Math.max(0, ...known.map((value) => -value));
  return {
    high: above && Math.max(above, below * SMALLEST_SIDE),
    low: -(below && Math.max(below, above * SMALLEST_SIDE)) || 0,
  };
}

export function scaleOf(values: readonly (number | null)[]): Scale {
  const ends = rangeOf(values);
  const high = roundUp(ends.high);
  const low = -roundUp(-ends.low) || 0;
  return { high, low, range: high - low || 1 };
}

export function shortValue(value: number, { unit, format, productUnit }: FigureStyle = MONEY): string {
  const size = Math.abs(value);
  const scale = SCALES.find(({ from }) => size >= from);
  const text = scale ? `${short.format(size / scale.from)}${SPACE}${scale.word}` : (size < 1 ? fraction : short).format(size);
  const sign = value < 0 ? MINUS_SIGN : "";
  if (format === "number") return `${sign}${text}`;
  if (unit === "sc" || unit === "kg" || unit === "t") return `${sign}${text}${SPACE}${unit}`;
  if (unit === "product_unit" && productUnit) return `${sign}${text}${SPACE}${productUnit}`;
  if (unit === "brl_per_sc") return `${sign}R$${SPACE}${text}/sc`;
  return unit === "brl" ? `${sign}R$${SPACE}${text}` : `${sign}${text}`;
}
