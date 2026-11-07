export const ACCESS_KEY_LENGTH = 44;
const ACCESS_KEY_PATTERN = /^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$/;
const MODEL_START = 20;
const NFE_MODEL = "55";
const ZERO_CODE = 48;

export const IMPORT_KEY_MESSAGES = {
  length: "A chave de acesso tem 44 caracteres.",
  invalid: "Chave de acesso inválida. Confira os caracteres.",
  model: "Importe aqui só NF-e (modelo 55).",
} as const;

export function normalizeImportKey(value: string): string {
  return value.toUpperCase().replace(/[^0-9A-Z]/g, "").slice(0, ACCESS_KEY_LENGTH);
}

export function groupImportKey(value: string): string {
  const key = normalizeImportKey(value);
  const groups: string[] = [];
  for (let start = 0; start < key.length; start += 4) groups.push(key.slice(start, start + 4));
  return groups.join(" ");
}

function checkDigit(first43: string): number {
  let sum = 0;
  let weight = 2;
  for (let index = first43.length - 1; index >= 0; index -= 1) {
    sum += (first43.charCodeAt(index) - ZERO_CODE) * weight;
    weight = weight === 9 ? 2 : weight + 1;
  }
  const remainder = sum % 11;
  return remainder < 2 ? 0 : 11 - remainder;
}

export function isValidImportKey(value: string): boolean {
  if (!ACCESS_KEY_PATTERN.test(value)) return false;
  return checkDigit(value.slice(0, -1)) === Number(value.slice(-1));
}

export function isModel55(key: string): boolean {
  return key.slice(MODEL_START, MODEL_START + 2) === NFE_MODEL;
}

export function importKeyMessage(value: string): string | null {
  const key = normalizeImportKey(value);
  if (key === "") return null;
  if (key.length !== ACCESS_KEY_LENGTH) return IMPORT_KEY_MESSAGES.length;
  if (!isValidImportKey(key)) return IMPORT_KEY_MESSAGES.invalid;
  return isModel55(key) ? null : IMPORT_KEY_MESSAGES.model;
}

export type ImportKeyParts = {
  issuerDocument: string;
  series: string;
  number: string;
  year: string;
  month: string;
};

export function importKeyParts(key: string): ImportKeyParts {
  return {
    year: `20${key.slice(2, 4)}`,
    month: key.slice(4, 6),
    issuerDocument: key.slice(6, 20),
    series: String(Number(key.slice(22, 25))),
    number: String(Number(key.slice(25, 34))),
  };
}

export function findImportKey(text: string): string | null {
  for (const line of text.split(/\r?\n/)) {
    const groups = line
      .toUpperCase()
      .split(/[\s.]+/)
      .filter((group) => group !== "");
    for (let start = 0; start < groups.length; start += 1) {
      let candidate = "";
      for (let end = start; end < groups.length; end += 1) {
        const group = groups[end];
        if (!/^[0-9A-Z]+$/.test(group)) break;
        candidate += group;
        if (candidate.length > ACCESS_KEY_LENGTH) break;
        if (
          candidate.length === ACCESS_KEY_LENGTH &&
          isValidImportKey(candidate) &&
          isModel55(candidate)
        ) {
          return candidate;
        }
      }
    }
  }
  return null;
}
