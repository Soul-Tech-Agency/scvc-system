import { decimalString } from "@/lib/formatters";
import { onlyDigits } from "@/lib/masks";
import { splitDecimalText } from "@/lib/number-text";

export const MAX_MONEY_DIGITS = 15;

const moneyNumber = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

export function centsFromDigits(digits: string): number | null {
  const significant = onlyDigits(digits).replace(/^0+(?=\d)/, "");
  if (significant === "") return null;
  return Number(significant.slice(0, MAX_MONEY_DIGITS));
}

export function formatMoneyInput(cents: number | null | undefined): string {
  if (cents == null) return "";
  return moneyNumber.format(decimalString(Math.abs(cents), 2));
}

export function parseMoneyText(text: string): number | null {
  const cleaned = text.replace(/R\$|\s/g, "");
  if (!/^[\d.,]+$/.test(cleaned)) return null;
  const parts = splitDecimalText(cleaned);
  if (!parts) return null;
  const { whole, fraction } = parts;
  if (fraction.length > 2) return null;
  if (whole === "" && fraction === "") return null;
  const digits = `${whole === "" ? "0" : whole}${fraction.padEnd(2, "0")}`;
  if (digits.replace(/^0+(?=\d)/, "").length > MAX_MONEY_DIGITS) return null;
  return Number(digits);
}
