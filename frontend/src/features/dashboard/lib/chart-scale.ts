import { MINUS_SIGN } from "@/lib/formatters";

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

export function shortMoney(value: number): string {
  const size = Math.abs(value);
  const scale = SCALES.find(({ from }) => size >= from);
  const text = scale ? `${short.format(size / scale.from)}${SPACE}${scale.word}` : short.format(size);
  return `${value < 0 ? MINUS_SIGN : ""}R$${SPACE}${text}`;
}
