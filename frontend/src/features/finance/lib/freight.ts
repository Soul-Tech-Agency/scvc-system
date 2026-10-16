import { splitDecimalText } from "@/lib/number-text";

import type { FreightTerms } from "./labels";

export const MEASURE_DECIMALS = 3;
const MEASURE_FACTOR = 1_000;

export type MeasureParse =
  | { status: "empty" }
  | { status: "ok"; thousandths: number; decimal: string }
  | { status: "zero" }
  | { status: "too-many-decimals" }
  | { status: "too-large" }
  | { status: "invalid" };

export function sanitizeMeasure(text: string): string {
  let result = "";
  let hasComma = false;
  for (const character of text) {
    if (character === ",") {
      if (hasComma) continue;
      hasComma = true;
      result += character;
    } else if (character === "." || /\d/.test(character)) {
      result += character;
    }
  }
  return result;
}

export function decimalOfThousandths(thousandths: number): string {
  const whole = Math.trunc(thousandths / MEASURE_FACTOR);
  const fraction = String(thousandths % MEASURE_FACTOR)
    .padStart(MEASURE_DECIMALS, "0")
    .replace(/0+$/, "");
  return fraction ? `${whole}.${fraction}` : `${whole}`;
}

export function parseMeasure(text: string): MeasureParse {
  const trimmed = text.replace(/\s/g, "");
  if (trimmed === "") return { status: "empty" };
  if (!/^[\d.,]+$/.test(trimmed)) return { status: "invalid" };
  const parts = splitDecimalText(trimmed);
  if (!parts) return { status: "invalid" };
  if (parts.fraction.length > MEASURE_DECIMALS) return { status: "too-many-decimals" };
  const whole = Number(parts.whole === "" ? "0" : parts.whole);
  const fraction = Number(parts.fraction.padEnd(MEASURE_DECIMALS, "0"));
  const thousandths = whole * MEASURE_FACTOR + fraction;
  if (!Number.isSafeInteger(thousandths)) return { status: "too-large" };
  if (thousandths === 0) return { status: "zero" };
  return { status: "ok", thousandths, decimal: decimalOfThousandths(thousandths) };
}

export function measureInputText(decimal: string | null | undefined): string {
  return decimal ? decimal.replace(".", ",") : "";
}

export function tonsOfKilograms(kilograms: number): string {
  const whole = Math.trunc(kilograms / MEASURE_FACTOR);
  const fraction = String(Math.abs(kilograms) % MEASURE_FACTOR).padStart(MEASURE_DECIMALS, "0");
  return `${whole},${fraction}`;
}

export function freightValue(rate: number, thousandths: number | null): number {
  if (thousandths === null) return rate;
  const doubled = BigInt(rate) * BigInt(thousandths) * BigInt(2) + BigInt(MEASURE_FACTOR);
  return Number(doubled / BigInt(2 * MEASURE_FACTOR));
}

export function companyPaysFor(direction: string, terms: FreightTerms): boolean {
  return (direction === "outbound" && terms === "cif") || (direction === "inbound" && terms === "fob");
}
