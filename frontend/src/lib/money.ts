import { decimalString } from "@/lib/formatters";
import { onlyDigits } from "@/lib/masks";
import { splitDecimalText } from "@/lib/number-text";

export const MONEY_CAP_CENTS = 10_000_000_000_000;
export const MONEY_TOO_LARGE_MESSAGE = "Informe um valor de até R$ 100.000.000.000,00.";

const moneyNumber = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

export function significantDigits(text: string): string {
  return onlyDigits(text).replace(/^0+(?=\d)/, "");
}

export function isKeepableCents(digits: string): boolean {
  return Number.isSafeInteger(Number(digits));
}

export function isWithinMoneyCap(digits: string): boolean {
  return isKeepableCents(digits) && Number(digits) <= MONEY_CAP_CENTS;
}

export function centsFromDigits(digits: string): number | null {
  const significant = significantDigits(digits);
  if (significant === "" || !isKeepableCents(significant)) return null;
  return Number(significant);
}

export function formatCentsDigits(digits: string): string {
  const padded = significantDigits(digits).padStart(3, "0");
  const whole = padded.slice(0, -2).replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  return `${whole},${padded.slice(-2)}`;
}

export function formatMoneyInput(cents: number | null | undefined): string {
  if (cents == null) return "";
  return moneyNumber.format(decimalString(Math.abs(cents), 2));
}

export function parseMoneyDigits(text: string): string | null {
  const cleaned = text.replace(/R\$|\s/g, "");
  if (!/^[\d.,]+$/.test(cleaned)) return null;
  const parts = splitDecimalText(cleaned);
  if (!parts) return null;
  const { whole, fraction } = parts;
  if (fraction.length > 2) return null;
  if (whole === "" && fraction === "") return null;
  return significantDigits(`${whole === "" ? "0" : whole}${fraction.padEnd(2, "0")}`);
}

export function parseMoneyText(text: string): number | null {
  const digits = parseMoneyDigits(text);
  return digits === null || !isKeepableCents(digits) ? null : Number(digits);
}
