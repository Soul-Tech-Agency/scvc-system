import { MINUS_SIGN } from "@/lib/formatters";

import { BUILDER } from "./texts";

const COMPLETE = /^(-?)(\d+)(?:,(\d+))?$/;
const MAX_WHOLE = 13;
const MAX_FRACTION = 6;

function normalize(text: string): string {
  return text.trim().replaceAll(".", "").replace(MINUS_SIGN, "-");
}

export function cleanFixedNumber(text: string): string {
  return text.replaceAll(".", "");
}

export function fixedNumberError(text: string): string | null {
  const value = normalize(text);
  if (value === "") return BUILDER.fixedRequired;
  const match = COMPLETE.exec(value);
  if (!match) return BUILDER.fixedInvalid;
  const [, , whole, fraction = ""] = match;
  return whole.length > MAX_WHOLE || fraction.length > MAX_FRACTION ? BUILDER.fixedTooLong : null;
}

export function fixedNumberToApi(text: string): string {
  return normalize(text).replace(",", ".");
}

export function groupDigits(digits: string): string {
  return digits.replace(/\B(?=(\d{3})+(?!\d))/g, ".");
}

export function fixedNumberFromApi(value: string): string {
  const [whole, fraction] = value.split(".");
  const sign = whole.startsWith("-") ? "-" : "";
  const digits = groupDigits(whole.replace("-", ""));
  return `${sign}${digits}${fraction === undefined ? "" : `,${fraction}`}`;
}

export function fixedNumberText(value: string): string {
  return fixedNumberFromApi(value).replace("-", MINUS_SIGN);
}
