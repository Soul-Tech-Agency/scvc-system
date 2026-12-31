import type { components } from "@/lib/api/schema";

export type ManualDiscountsBody = components["schemas"]["ManualDiscountsBody"];
export type ManualDiscountKind = keyof ManualDiscountsBody;
export type ManualDiscountsInput = Record<ManualDiscountKind, string>;

export const MANUAL_DISCOUNTS: readonly { kind: ManualDiscountKind; label: string }[] = [
  { kind: "moisture", label: "Umidade" },
  { kind: "impurity", label: "Impureza" },
  { kind: "burnt", label: "Ardido" },
  { kind: "broken", label: "Quebrado" },
  { kind: "damaged", label: "Avariado" },
];

export const NO_MANUAL_DISCOUNTS: Readonly<ManualDiscountsInput> = {
  moisture: "",
  impurity: "",
  burnt: "",
  broken: "",
  damaged: "",
};

const THOUSANDTHS_OF_PERCENT = 1_000;
const WHOLE = 100 * THOUSANDTHS_OF_PERCENT;

function toGram(parts: number): number {
  return Math.floor((parts + WHOLE / 2) / WHOLE);
}

function thousandths(percentage: string | null | undefined): number {
  return percentage ? Math.round(Number(percentage) * THOUSANDTHS_OF_PERCENT) : 0;
}

export function sumsAboveWhole(percentages: ManualDiscountsBody): boolean {
  return MANUAL_DISCOUNTS.reduce((sum, { kind }) => sum + thousandths(percentages[kind]), 0) > WHOLE;
}

export type ManualDiscountLine = { kind: ManualDiscountKind; label: string; percentage: string; grams: number };

export function manualDiscountLines(netGrams: number, percentages: ManualDiscountsBody): ManualDiscountLine[] {
  const lines = MANUAL_DISCOUNTS.flatMap(({ kind, label }) => {
    const percentage = percentages[kind];
    const parts = netGrams * thousandths(percentage);
    return percentage && thousandths(percentage) > 0 ? [{ kind, label, percentage, parts, grams: toGram(parts) }] : [];
  });
  if (lines.length === 0) return [];
  const total = lines.reduce((sum, line) => sum + line.parts, 0);
  const rounded = lines.reduce((sum, line) => sum + line.grams, 0);
  const leftOver = netGrams - toGram(netGrams * WHOLE - total) - rounded;
  const largest = lines.reduce((best, line) => (line.parts > best.parts ? line : best));
  return lines.map(({ kind, label, percentage, grams }) => ({
    kind,
    label,
    percentage,
    grams: kind === largest.kind ? Math.max(grams + leftOver, 0) : grams,
  }));
}

export function manualDiscountsTotal(netGrams: number, percentages: ManualDiscountsBody): number {
  return manualDiscountLines(netGrams, percentages).reduce((sum, line) => sum + line.grams, 0);
}

export function manualDiscountsText(percentages: ManualDiscountsBody): string {
  return MANUAL_DISCOUNTS.flatMap(({ kind, label }) => {
    const percentage = percentages[kind];
    return percentage ? [`${label} ${percentage.replace(".", ",")}%`] : [];
  }).join(", ");
}
