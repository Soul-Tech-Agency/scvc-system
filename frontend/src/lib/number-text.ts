const GROUPED_THOUSANDS = /^[1-9]\d{0,2}(?:\.\d{3})+$/;
const DIGITS = /^\d*$/;
const DECIMAL_DOT = /^(\d*)\.(\d+)$/;

export type DecimalParts = { whole: string; fraction: string };

function wholePart(text: string): string | null {
  if (DIGITS.test(text)) return text;
  if (GROUPED_THOUSANDS.test(text)) return text.replace(/\./g, "");
  return null;
}

export function splitDecimalText(text: string): DecimalParts | null {
  const commas = text.split(",");
  if (commas.length > 2) return null;
  if (commas.length === 2) {
    const whole = wholePart(commas[0]);
    if (whole === null || !DIGITS.test(commas[1])) return null;
    return { whole, fraction: commas[1] };
  }
  const whole = wholePart(text);
  if (whole !== null) return { whole, fraction: "" };
  const decimal = DECIMAL_DOT.exec(text);
  if (!decimal) return null;
  return { whole: decimal[1], fraction: decimal[2] };
}

export type DecimalTextResult =
  | { status: "empty" }
  | { status: "ok"; value: `${number}` }
  | { status: "too-many-decimals" }
  | { status: "invalid" };

export function canonicalDecimal(whole: string, fraction: string, negative = false): `${number}` {
  const digits = whole.replace(/^0+(?=\d)/, "") || "0";
  const decimals = fraction.replace(/0+$/, "");
  const text = decimals ? `${digits}.${decimals}` : digits;
  const isZero = /^0(?:\.0*)?$/.test(text);
  return `${negative && !isZero ? "-" : ""}${text}` as `${number}`;
}

export function parseDecimalText(
  text: string,
  maxDecimals: number,
  { allowNegative = false }: { allowNegative?: boolean } = {},
): DecimalTextResult {
  const trimmed = text.replace(/\s/g, "");
  if (trimmed === "") return { status: "empty" };
  const negative = allowNegative && /^[-−]/.test(trimmed);
  const unsigned = negative ? trimmed.slice(1) : trimmed;
  if (unsigned === "" || !/^[\d.,]+$/.test(unsigned)) return { status: "invalid" };
  const parts = splitDecimalText(unsigned);
  if (!parts || (parts.whole === "" && parts.fraction === "")) return { status: "invalid" };
  if (parts.fraction.length > maxDecimals) return { status: "too-many-decimals" };
  return { status: "ok", value: canonicalDecimal(parts.whole, parts.fraction, negative) };
}

export function decimalInputText(value: string | null | undefined): string {
  if (value == null || value === "") return "";
  return value.replace(".", ",");
}

const groupedNumbers = new Map<string, Intl.NumberFormat>();

export function formatDecimalString(
  value: string,
  { minDecimals = 0, maxDecimals = 3 }: { minDecimals?: number; maxDecimals?: number } = {},
): string {
  const key = `${minDecimals}:${maxDecimals}`;
  let formatter = groupedNumbers.get(key);
  if (!formatter) {
    formatter = new Intl.NumberFormat("pt-BR", {
      minimumFractionDigits: minDecimals,
      maximumFractionDigits: maxDecimals,
      roundingMode: "halfExpand",
    });
    groupedNumbers.set(key, formatter);
  }
  const negative = value.startsWith("-");
  const formatted = formatter.format((negative ? value.slice(1) : value) as `${number}`);
  return negative && /[1-9]/.test(formatted) ? `−${formatted}` : formatted;
}
