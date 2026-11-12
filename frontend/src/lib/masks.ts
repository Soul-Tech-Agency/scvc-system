const CPF_LENGTH = 11;
const CNPJ_LENGTH = 14;
const CNPJ_BASE_LENGTH = 12;
const PHONE_MAX_LENGTH = 11;
const CEP_LENGTH = 8;
const BRAZIL_CODE = "55";

const CPF_PATTERN = "###.###.###-##";
const CNPJ_PATTERN = "##.###.###/####-##";
const PHONE_LANDLINE_PATTERN = "(##) ####-####";
const PHONE_MOBILE_PATTERN = "(##) #####-####";
const CEP_PATTERN = "#####-###";

export function onlyDigits(value: string): string {
  return value.replace(/\D/g, "");
}

export function applyPattern(value: string, pattern: string): string {
  let result = "";
  let index = 0;
  for (const slot of pattern) {
    if (index >= value.length) break;
    if (slot === "#") {
      result += value[index];
      index += 1;
    } else {
      result += slot;
    }
  }
  return result;
}

function alphanumeric(value: string): string {
  return value.replace(/[^0-9A-Za-z]/g, "").toUpperCase();
}

function isCpfLike(characters: string): boolean {
  return characters.length <= CPF_LENGTH && /^\d*$/.test(characters);
}

function normalizeCnpj(value: string): string {
  const characters = alphanumeric(value);
  const base = characters.slice(0, CNPJ_BASE_LENGTH);
  const checkDigits = onlyDigits(characters.slice(CNPJ_BASE_LENGTH)).slice(
    0,
    CNPJ_LENGTH - CNPJ_BASE_LENGTH,
  );
  return `${base}${checkDigits}`;
}

export function normalizeDocument(value: string): string {
  const characters = alphanumeric(value);
  return isCpfLike(characters) ? characters : normalizeCnpj(characters);
}

export function maskCpf(value: string): string {
  return applyPattern(onlyDigits(value).slice(0, CPF_LENGTH), CPF_PATTERN);
}

export function maskCnpj(value: string): string {
  return applyPattern(normalizeCnpj(value), CNPJ_PATTERN);
}

export function maskDocument(value: string | null | undefined): string {
  if (!value) return "";
  const normalized = normalizeDocument(value);
  return isCpfLike(normalized) ? maskCpf(normalized) : maskCnpj(normalized);
}

export function normalizePhone(value: string): string {
  const trimmed = value.trim();
  let digits = onlyDigits(trimmed);
  const hasCountryCode =
    digits.startsWith(BRAZIL_CODE) &&
    (trimmed.startsWith("+") || digits.length > PHONE_MAX_LENGTH);
  if (hasCountryCode) digits = digits.slice(BRAZIL_CODE.length);
  return digits.slice(0, PHONE_MAX_LENGTH);
}

export function maskPhone(value: string): string {
  const digits = normalizePhone(value);
  const pattern =
    digits.length > 10 ? PHONE_MOBILE_PATTERN : PHONE_LANDLINE_PATTERN;
  return applyPattern(digits, pattern);
}

export function toApiPhone(value: string): string {
  const digits = normalizePhone(value);
  return digits ? `+${BRAZIL_CODE}${digits}` : "";
}

export function normalizeCep(value: string): string {
  return onlyDigits(value).slice(0, CEP_LENGTH);
}

export function maskCep(value: string): string {
  return applyPattern(normalizeCep(value), CEP_PATTERN);
}

const DATE_LENGTH = 8;
const DATE_PATTERN = "##/##/####";

export function maskDate(value: string): string {
  return applyPattern(onlyDigits(value).slice(0, DATE_LENGTH), DATE_PATTERN);
}

const TIME_LENGTH = 4;
const TIME_PATTERN = "##:##";

export function maskTime(value: string): string {
  return applyPattern(onlyDigits(value).slice(0, TIME_LENGTH), TIME_PATTERN);
}

const PHONE_CHARACTERS = /^[\d()+\s-]*$/;

export function isPhoneLike(text: string): boolean {
  const trimmed = text.trim();
  return /^[\d(+]/.test(trimmed) && PHONE_CHARACTERS.test(trimmed);
}

export type ContactKind = "empty" | "email" | "phone" | "unknown";

export function contactKind(text: string): ContactKind {
  const trimmed = text.trim();
  if (trimmed === "") return "empty";
  if (trimmed.includes("@")) return "email";
  return PHONE_CHARACTERS.test(trimmed) ? "phone" : "unknown";
}

export function displayContact(raw: string): string {
  return isPhoneLike(raw) ? maskPhone(raw) || raw.trim() : raw;
}

function digitCount(text: string): number {
  return onlyDigits(text).length;
}

function rawPosition(raw: string, display: string, position: number): number {
  if (position >= display.length) return raw.length;
  const shownDigits = digitCount(display.slice(0, position));
  if (shownDigits === 0) return 0;
  const target = shownDigits + Math.max(0, digitCount(raw) - digitCount(display));
  let seen = 0;
  for (let index = 0; index < raw.length; index += 1) {
    if (/\d/.test(raw[index])) {
      seen += 1;
      if (seen === target) return index + 1;
    }
  }
  return raw.length;
}

export function editContact(raw: string, next: string): string {
  const display = displayContact(raw);
  if (display === raw) return next;
  let start = 0;
  while (start < display.length && start < next.length && display[start] === next[start]) {
    start += 1;
  }
  let end = 0;
  while (
    end < display.length - start &&
    end < next.length - start &&
    display[display.length - 1 - end] === next[next.length - 1 - end]
  ) {
    end += 1;
  }
  const from = rawPosition(raw, display, start);
  const to = Math.max(from, rawPosition(raw, display, display.length - end));
  return `${raw.slice(0, from)}${next.slice(start, next.length - end)}${raw.slice(to)}`;
}

export function toApiContact(text: string): string {
  const trimmed = text.trim();
  const kind = contactKind(trimmed);
  if (kind === "email") return trimmed.toLowerCase();
  if (kind === "phone") return toApiPhone(trimmed) || trimmed;
  return trimmed;
}

export function isPhoneContact(contact: string): boolean {
  return !contact.includes("@");
}
