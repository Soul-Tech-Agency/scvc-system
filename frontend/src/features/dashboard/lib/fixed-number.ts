import { MINUS_SIGN } from "@/lib/formatters";

import { BUILDER } from "./texts";

const COMPLETE = /^(-?)(\d+)(?:,(\d+))?$/;
const MAX_WHOLE = 13;
const MAX_FRACTION = 6;

function normalize(text: string): string {
  return text.trim().replace(MINUS_SIGN, "-");
}

export function fixedNumberError(text: string): string | null {
  const value = normalize(text);
  if (value === "") return BUILDER.fixedRequired;
  if (value.includes(".")) return BUILDER.fixedWithDot;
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
  return value.replace(".", ",");
}

export function fixedNumberText(value: string): string {
  const [whole, fraction] = value.replace("-", "").split(".");
  const sign = value.startsWith("-") ? MINUS_SIGN : "";
  return `${sign}${groupDigits(whole)}${fraction === undefined ? "" : `,${fraction}`}`;
}
