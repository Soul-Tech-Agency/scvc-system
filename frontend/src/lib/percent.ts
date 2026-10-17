import { EMPTY_VALUE, decimalString } from "@/lib/formatters";

export const PERCENT_DECIMALS = 2;
export const MAX_RATE_HUNDREDTHS = 10_000;

export const PERCENT_MESSAGES = {
  required: "Informe o percentual.",
  range: "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.",
};

export type PercentParseResult =
  | { status: "empty" }
  | { status: "ok"; hundredths: number }
  | { status: "too-many-decimals" }
  | { status: "invalid" };

const PERCENT_TEXT = /^(\d*)(?:[.,](\d*))?$/;

const twoDecimals = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: PERCENT_DECIMALS,
  maximumFractionDigits: PERCENT_DECIMALS,
});

export function parsePercentText(text: string): PercentParseResult {
  const trimmed = text.replace(/[\s%]/g, "");
  if (trimmed === "") return { status: "empty" };
  const match = PERCENT_TEXT.exec(trimmed);
  if (!match) return { status: "invalid" };
  const whole = match[1];
  const fraction = match[2] ?? "";
  if (whole === "" && fraction === "") return { status: "invalid" };
  if (fraction.length > PERCENT_DECIMALS) return { status: "too-many-decimals" };
  const hundredths = Number(`${whole || "0"}${fraction.padEnd(PERCENT_DECIMALS, "0")}`);
  if (!Number.isSafeInteger(hundredths)) return { status: "invalid" };
  return { status: "ok", hundredths };
}

export function rateHundredths(rate: string | null | undefined): number | null {
  if (rate == null) return null;
  const parsed = parsePercentText(rate);
  return parsed.status === "ok" ? parsed.hundredths : null;
}

export function rateFromHundredths(hundredths: number): `${number}` {
  return decimalString(hundredths, PERCENT_DECIMALS);
}

export function isRateInRange(hundredths: number): boolean {
  return hundredths > 0 && hundredths <= MAX_RATE_HUNDREDTHS;
}

export function percentInputText(rate: string | null | undefined): string {
  const hundredths = rateHundredths(rate);
  if (hundredths === null) return "";
  return rateFromHundredths(hundredths).replace(".", ",");
}

export function formatPercent(rate: string | null | undefined): string {
  const hundredths = rateHundredths(rate);
  if (hundredths === null) return EMPTY_VALUE;
  return `${twoDecimals.format(rateFromHundredths(hundredths))}%`;
}
