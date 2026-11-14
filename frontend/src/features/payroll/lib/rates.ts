import { EMPTY_VALUE } from "@/lib/formatters";

export const MAX_RATE = 10_000;
export const FAP_MIN = 5_000;
export const FAP_MAX = 20_000;
export const FAP_DEFAULT = 10_000;

const twoDecimals = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const fourDecimals = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 4, maximumFractionDigits: 4 });

export function formatRate(hundredths: number | null | undefined): string {
  if (hundredths === null || hundredths === undefined) return EMPTY_VALUE;
  return `${twoDecimals.format(hundredths / 100)}%`;
}

export function formatFap(tenThousandths: number | null | undefined): string {
  if (tenThousandths === null || tenThousandths === undefined) return EMPTY_VALUE;
  return fourDecimals.format(tenThousandths / 10_000);
}

export function rateText(hundredths: number): string {
  const whole = Math.floor(hundredths / 100);
  const fraction = String(hundredths % 100).padStart(2, "0");
  return `${whole}.${fraction}`;
}

export function fapText(tenThousandths: number): string {
  const whole = Math.floor(tenThousandths / 10_000);
  const fraction = String(tenThousandths % 10_000).padStart(4, "0");
  return `${whole},${fraction}`;
}

const FAP_PATTERN = /^(\d+)(?:[.,](\d{1,4}))?$/;

export function parseFap(text: string): number | null {
  const match = FAP_PATTERN.exec(text.trim());
  if (!match) return null;
  const value = Number(`${match[1]}${(match[2] ?? "").padEnd(4, "0")}`);
  return Number.isSafeInteger(value) ? value : null;
}
