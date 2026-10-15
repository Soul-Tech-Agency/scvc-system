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
