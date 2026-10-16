import { applyPattern, normalizePhone, onlyDigits } from "@/lib/masks";

export const NCM_LENGTH = 8;
export const ACCESS_KEY_LENGTH = 44;
const NCM_PATTERN = "####.##.##";
const ACCESS_KEY_GROUP = 4;
const HIDDEN = "•";

export const NCM_MESSAGES = {
  required: "Informe o NCM.",
  invalid: "NCM inválido. Use 8 números.",
} as const;

export const ACCESS_KEY_MESSAGES = {
  required: "Informe a chave de acesso.",
  length: "A chave de acesso tem 44 números.",
  checkDigit: "Chave de acesso inválida. Confira os números.",
} as const;

export function normalizeNcm(value: string): string {
  return onlyDigits(value).slice(0, NCM_LENGTH);
}

export function maskNcm(value: string): string {
  return applyPattern(normalizeNcm(value), NCM_PATTERN);
}

export function ncmMessage(value: string): string | null {
  const digits = normalizeNcm(value);
  if (digits === "") return NCM_MESSAGES.required;
  return digits.length === NCM_LENGTH ? null : NCM_MESSAGES.invalid;
}

export function normalizeAccessKey(value: string): string {
  return onlyDigits(value).slice(0, ACCESS_KEY_LENGTH);
}

export function groupAccessKey(value: string): string {
  const digits = normalizeAccessKey(value);
  const groups: string[] = [];
  for (let start = 0; start < digits.length; start += ACCESS_KEY_GROUP) {
    groups.push(digits.slice(start, start + ACCESS_KEY_GROUP));
  }
  return groups.join(" ");
}

export function accessKeyCheckDigit(first43: string): number {
  let sum = 0;
  let weight = 2;
  for (let index = first43.length - 1; index >= 0; index -= 1) {
    sum += Number(first43[index]) * weight;
    weight = weight === 9 ? 2 : weight + 1;
  }
  const remainder = sum % 11;
  return remainder < 2 ? 0 : 11 - remainder;
}

export function isValidAccessKey(value: string): boolean {
  const digits = onlyDigits(value);
  if (digits.length !== ACCESS_KEY_LENGTH) return false;
  return accessKeyCheckDigit(digits.slice(0, -1)) === Number(digits.slice(-1));
}

export function accessKeyMessage(value: string): string | null {
  const digits = normalizeAccessKey(value);
  if (digits === "") return ACCESS_KEY_MESSAGES.required;
  if (digits.length !== ACCESS_KEY_LENGTH) return ACCESS_KEY_MESSAGES.length;
  return isValidAccessKey(digits) ? null : ACCESS_KEY_MESSAGES.checkDigit;
}

export function hideEmail(email: string): string {
  const at = email.lastIndexOf("@");
  if (at <= 0) return email;
  return `${email.charAt(0)}${HIDDEN.repeat(3)}${email.slice(at)}`;
}

export function hidePhone(phone: string): string {
  const digits = normalizePhone(phone);
  if (digits.length < 10) return phone;
  const hidden = HIDDEN.repeat(digits.length - 6);
  return `(${digits.slice(0, 2)}) ${hidden}-${digits.slice(-4)}`;
}

export function hideContact(contact: string): string {
  return contact.includes("@") ? hideEmail(contact) : hidePhone(contact);
}
