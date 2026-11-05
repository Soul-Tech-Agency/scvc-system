// The browser mirrors the digitable-line rules only to show the result at once (design 3.3.2).
// The API derives the due date and the amount and is the authority (ADR 0016, Decision 2).

export const LINE_TEXTS = {
  length: "A linha digitável tem 47 ou 48 números.",
  invalid: "Linha digitável inválida. Confira os números.",
} as const;

const DAY_MS = 86_400_000;
const OLD_BASE = Date.UTC(1997, 9, 7);
const NEW_BASE = Date.UTC(2025, 1, 22);
const WINDOW_PAST_DAYS = 3_000;
const WINDOW_FUTURE_DAYS = 5_500;

export function normalizeLine(value: string): string {
  return value.replace(/\D/g, "").slice(0, 48);
}

export function maskLine(value: string): string {
  const digits = normalizeLine(value);
  if (digits.length === 48 || digits.startsWith("8")) {
    return (digits.match(/.{1,12}/g) ?? []).join(" ");
  }
  const parts = [digits.slice(0, 5), digits.slice(5, 10), digits.slice(10, 15), digits.slice(15, 21), digits.slice(21, 26), digits.slice(26, 32), digits.slice(32, 33), digits.slice(33)];
  const [a, b, c, d, e, f, g, h] = parts;
  return [`${a}${b ? `.${b}` : ""}`, `${c}${d ? `.${d}` : ""}`, `${e}${f ? `.${f}` : ""}`, g, h].filter((part) => part !== "").join(" ");
}

function mod10(digits: string): number {
  let sum = 0;
  let weight = 2;
  for (let index = digits.length - 1; index >= 0; index -= 1) {
    const product = Number(digits[index]) * weight;
    sum += product > 9 ? product - 9 : product;
    weight = weight === 2 ? 1 : 2;
  }
  return (10 - (sum % 10)) % 10;
}

function mod11(digits: string): number {
  let sum = 0;
  let weight = 2;
  for (let index = digits.length - 1; index >= 0; index -= 1) {
    sum += Number(digits[index]) * weight;
    weight = weight === 9 ? 2 : weight + 1;
  }
  const remainder = sum % 11;
  return remainder < 2 ? 0 : 11 - remainder;
}

function bankBarcodeDigit(barcodeWithoutDigit: string): number {
  const value = 11 - (barcodeWithoutDigit.split("").reduceRight(
    (state, char) => ({
      sum: state.sum + Number(char) * state.weight,
      weight: state.weight === 9 ? 2 : state.weight + 1,
    }),
    { sum: 0, weight: 2 },
  ).sum % 11);
  return value === 0 || value === 10 || value === 11 ? 1 : value;
}

export function isValidBankLine(line: string): boolean {
  if (!/^\d{47}$/.test(line)) return false;
  const blocks: [string, string][] = [
    [line.slice(0, 9), line.slice(9, 10)],
    [line.slice(10, 20), line.slice(20, 21)],
    [line.slice(21, 31), line.slice(31, 32)],
  ];
  if (!blocks.every(([body, digit]) => mod10(body) === Number(digit))) return false;
  const barcode = `${line.slice(0, 4)}${line.slice(33, 47)}${line.slice(4, 9)}${line.slice(10, 20)}${line.slice(21, 31)}`;
  return bankBarcodeDigit(barcode) === Number(line[32]);
}

export function isValidUtilityLine(line: string): boolean {
  if (!/^8\d{47}$/.test(line)) return false;
  const useMod10 = line[2] === "6" || line[2] === "7";
  const check = useMod10 ? mod10 : mod11;
  for (let block = 0; block < 4; block += 1) {
    const body = line.slice(block * 12, block * 12 + 11);
    if (check(body) !== Number(line[block * 12 + 11])) return false;
  }
  return true;
}

export function lineProblem(value: string): string | null {
  const digits = normalizeLine(value);
  if (digits === "") return null;
  if (digits.length !== 47 && digits.length !== 48) return LINE_TEXTS.length;
  const valid = digits.length === 47 ? isValidBankLine(digits) : isValidUtilityLine(digits);
  return valid ? null : LINE_TEXTS.invalid;
}

function isoDate(ms: number): string {
  return new Date(ms).toISOString().slice(0, 10);
}

export function dueDateFromFactor(factor: number, today: Date = new Date()): string | null {
  if (factor < 1_000 || factor > 9_999) return null;
  const now = Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate());
  const candidates = [OLD_BASE + factor * DAY_MS, NEW_BASE + (factor - 1_000) * DAY_MS].filter(
    (ms) => ms >= now - WINDOW_PAST_DAYS * DAY_MS && ms <= now + WINDOW_FUTURE_DAYS * DAY_MS,
  );
  if (candidates.length === 0) return null;
  candidates.sort((a, b) => Math.abs(a - now) - Math.abs(b - now));
  return isoDate(candidates[0]);
}

export type LineDerivation = { due_on: string | null; amount: number | null };

/** Only meaningful for a valid line. */
export function deriveFromLine(value: string, today: Date = new Date()): LineDerivation {
  const line = normalizeLine(value);
  if (line.length === 47) {
    const factor = Number(line.slice(33, 37));
    const cents = Number(line.slice(37, 47));
    return { due_on: dueDateFromFactor(factor, today), amount: cents > 0 ? cents : null };
  }
  if (line.length === 48 && (line[2] === "6" || line[2] === "8")) {
    const barcode = [0, 1, 2, 3].map((block) => line.slice(block * 12, block * 12 + 11)).join("");
    const cents = Number(barcode.slice(4, 15));
    return { due_on: null, amount: cents > 0 ? cents : null };
  }
  return { due_on: null, amount: null };
}
