// Amendment 6 (NT Conjunta 2025.001): a key is 44 characters, [0-9]{6}[0-9A-Z]{12}[0-9]{26}.
// The mod-11 check digit runs over the first 43 characters valued at ASCII - 48.

export const ACCESS_KEY_LENGTH = 44;
const KEY_PATTERN = /^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$/;
const GROUP = 4;

export const ACCESS_KEY_TEXTS = {
  length: "A chave de acesso tem 44 caracteres.",
  invalid: "Chave de acesso inválida. Confira os números.",
} as const;

export function normalizeAccessKey(value: string): string {
  return value.replace(/[\s.]/g, "").toUpperCase().replace(/[^0-9A-Z]/g, "").slice(0, ACCESS_KEY_LENGTH);
}

export function groupAccessKey(value: string): string {
  const key = normalizeAccessKey(value);
  const groups: string[] = [];
  for (let start = 0; start < key.length; start += GROUP) groups.push(key.slice(start, start + GROUP));
  return groups.join(" ");
}

export function accessKeyCheckDigit(first43: string): number {
  let sum = 0;
  let weight = 2;
  for (let index = first43.length - 1; index >= 0; index -= 1) {
    sum += (first43.charCodeAt(index) - 48) * weight;
    weight = weight === 9 ? 2 : weight + 1;
  }
  const remainder = sum % 11;
  return remainder < 2 ? 0 : 11 - remainder;
}

export function isValidAccessKey(value: string): boolean {
  const key = normalizeAccessKey(value);
  if (!KEY_PATTERN.test(key)) return false;
  return accessKeyCheckDigit(key.slice(0, -1)) === Number(key.slice(-1));
}

export function accessKeyProblem(value: string): string | null {
  const key = normalizeAccessKey(value);
  if (key === "") return null;
  if (key.length !== ACCESS_KEY_LENGTH) return ACCESS_KEY_TEXTS.length;
  return isValidAccessKey(key) ? null : ACCESS_KEY_TEXTS.invalid;
}
