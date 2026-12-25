import { MINUS_SIGN } from "@/lib/formatters";

import type { Card, CardFormat, CardValue, Catalog, FigureUnit, LayoutCard, MetricLeaf } from "../api/types";
import { groupDigits } from "./fixed-number";
import { metricLeavesOf } from "./leaves";
import { findProduct } from "./metrics";
import { reachedFrom } from "./references";

const REAL = "R$";
const SPACE = "\u00a0";
const PER: Partial<Record<FigureUnit, string>> = {
  brl_per_sc: "/sc",
  brl_per_kg: "/kg",
  brl_per_t: "/t",
  brl_per_ha: "/ha",
};
const SUFFIX: Partial<Record<FigureUnit, string>> = { sc: "sc", kg: "kg", t: "t", sc_per_ha: "sc/ha" };
const UNIT_NAMES: Record<Exclude<FigureUnit, "product_unit">, string> = {
  brl: REAL,
  sc: "sc",
  kg: "kg",
  t: "t",
  brl_per_sc: "R$/sc",
  brl_per_kg: "R$/kg",
  brl_per_t: "R$/t",
  brl_per_ha: "R$/ha",
  sc_per_ha: "sc/ha",
  count: "quantidade",
  none: "sem unidade",
};

export type Figure = { text: string; short: string; negative: boolean; money: boolean; isTooLarge: boolean };

const TRILLION = 12;
const SCALES = [
  ["mil", 3],
  ["mi", 6],
  ["bi", 9],
  ["trilhões", TRILLION],
] as const;

function tenthsOf(whole: string, zeros: number): string {
  const size = BigInt(10) ** BigInt(zeros);
  return String((BigInt(whole) * BigInt(10) + size / BigInt(2)) / size);
}

function shorten(whole: string): string | null {
  const largest = SCALES.findLastIndex(([, zeros]) => whole.length > zeros);
  if (largest < 0) return null;
  const isRoundedUp = tenthsOf(whole, SCALES[largest][1]).length > 4 && largest < SCALES.length - 1;
  const [name, zeros] = SCALES[isRoundedUp ? largest + 1 : largest];
  const tenths = tenthsOf(whole, zeros);
  const fraction = tenths.endsWith("0") ? "" : `,${tenths.slice(-1)}`;
  const scale = zeros === TRILLION && tenths.length === 2 && tenths < "20" ? "trilhão" : name;
  return `${groupDigits(tenths.slice(0, -1))}${fraction}${SPACE}${scale}`;
}

export function formatFigure(
  value: string,
  unit: FigureUnit | null,
  format: CardFormat,
  productUnit: string | null = null,
): Figure {
  const [whole, fraction] = value.replace("-", "").split(".");
  const isZero = /^0*$/.test(`${whole}${fraction ?? ""}`);
  const negative = value.startsWith("-") && !isZero;
  const digits = `${groupDigits(whole)}${fraction === undefined ? "" : `,${fraction}`}`;
  const sign = negative ? MINUS_SIGN : "";
  const money = unit === "brl" || (unit !== null && PER[unit] !== undefined);
  const isTooLarge = BigInt(`${whole}${fraction ?? ""}`) > BigInt(Number.MAX_SAFE_INTEGER);
  const textOf = (digits: string) => {
    if (format === "percent") return `${sign}${digits}${SPACE}%`;
    if (format === "number" || unit === null) return `${sign}${digits}`;
    if (money) return `${sign}${REAL}${SPACE}${digits}${PER[unit] ?? ""}`;
    const suffix = unit === "product_unit" ? productUnit : SUFFIX[unit];
    return `${sign}${digits}${suffix ? `${SPACE}${suffix}` : ""}`;
  };
  return { text: textOf(digits), short: textOf(shorten(whole) ?? digits), negative, money, isTooLarge };
}

function figuresOf({ formula }: Pick<Card, "formula">, cards: readonly LayoutCard[]): MetricLeaf[] {
  return [{ formula }, ...reachedFrom(formula, cards)].flatMap((card) => metricLeavesOf(card.formula));
}

export function productUnitOf(
  card: Pick<Card, "formula">,
  catalog: Catalog | undefined,
  cards: readonly LayoutCard[] = [],
): string | null {
  const labels = figuresOf(card, cards)
    .map((leaf) => findProduct(catalog, leaf.params?.product_id))
    .filter((product) => product !== null && !product.grain)
    .map((product) => product?.unit_label ?? "");
  return new Set(labels).size === 1 ? labels[0] : null;
}

export function mixedUnitsText(
  value: Pick<CardValue, "warnings">,
  card: Pick<Card, "formula">,
  catalog: Catalog | undefined,
  cards: readonly LayoutCard[] = [],
): string | null {
  const warning = value.warnings.find((item) => item.code === "mixed_units");
  if (!warning) return null;
  const ownUnits = [
    ...new Set(
      figuresOf(card, cards)
        .map((leaf) => findProduct(catalog, leaf.params?.product_id))
        .flatMap((product) => (product && !product.grain ? [product.unit_label] : [])),
    ),
  ];
  const names = [
    ...new Set(
      warning.units.flatMap((unit) =>
        unit === "product_unit" ? (ownUnits.length > 0 ? ownUnits : ["unidade do produto"]) : [UNIT_NAMES[unit]],
      ),
    ),
  ];
  return new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(names);
}
