import { onlyDigits } from "@/lib/masks";

const CPF_LENGTH = 11;
const CNPJ_LENGTH = 14;
const CNPJ_FIRST_WEIGHTS = [5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
const CNPJ_SECOND_WEIGHTS = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
const CEP_LENGTH = 8;

const DAYS_IN_MONTH = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

const CALENDAR_DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const BRAZILIAN_DATE = /^(\d{2})\/(\d{2})\/(\d{4})$/;

function isRepeated(value: string): boolean {
  return /^(.)\1*$/.test(value);
}

function moduloElevenDigit(sum: number): number {
  const remainder = sum % 11;
  return remainder < 2 ? 0 : 11 - remainder;
}

function cpfDigit(digits: string, length: number): number {
  let sum = 0;
  for (let index = 0; index < length; index += 1) {
    sum += Number(digits[index]) * (length + 1 - index);
  }
  return moduloElevenDigit(sum);
}

export function isValidCpf(value: string): boolean {
  if (!/^\d{11}$/.test(value) || isRepeated(value)) return false;
  return (
    cpfDigit(value, 9) === Number(value[9]) &&
    cpfDigit(value, 10) === Number(value[10])
  );
}

function cnpjDigit(characters: string, weights: readonly number[]): number {
  let sum = 0;
  weights.forEach((weight, index) => {
    sum += (characters.charCodeAt(index) - 48) * weight;
  });
  return moduloElevenDigit(sum);
}

export function isValidCnpj(value: string): boolean {
  if (!/^[0-9A-Z]{12}\d{2}$/.test(value) || isRepeated(value)) return false;
  return (
    cnpjDigit(value, CNPJ_FIRST_WEIGHTS) === Number(value[12]) &&
    cnpjDigit(value, CNPJ_SECOND_WEIGHTS) === Number(value[13])
  );
}

export type DocumentCheck = "empty" | "valid" | "invalid-cpf" | "invalid-cnpj" | "incomplete";

export function checkDocument(value: string): DocumentCheck {
  if (value === "") return "empty";
  if (value.length === CPF_LENGTH) {
    return isValidCpf(value) ? "valid" : "invalid-cpf";
  }
  if (value.length === CNPJ_LENGTH) {
    return isValidCnpj(value) ? "valid" : "invalid-cnpj";
  }
  return "incomplete";
}

export type PhoneCheck = "empty" | "valid" | "short" | "invalid";

const BRAZIL_CODE = "55";
const PHONE_MIN_LENGTH = 10;
const PHONE_MAX_LENGTH = 11;

function nationalDigits(value: string): string | null {
  const trimmed = value.trim();
  const digits = onlyDigits(trimmed);
  if (trimmed.startsWith("+")) {
    return digits.startsWith(BRAZIL_CODE) ? digits.slice(BRAZIL_CODE.length) : null;
  }
  if (digits.length > PHONE_MAX_LENGTH && digits.startsWith(BRAZIL_CODE)) {
    return digits.slice(BRAZIL_CODE.length);
  }
  return digits;
}

export function checkPhone(value: string): PhoneCheck {
  const digits = nationalDigits(value);
  if (digits === null) return "invalid";
  if (digits === "") return "empty";
  if (digits.length < PHONE_MIN_LENGTH) return "short";
  if (digits.length > PHONE_MAX_LENGTH) return "invalid";
  if (digits[0] === "0" || digits[1] === "0") return "invalid";
  return "valid";
}

export function isValidCep(value: string): boolean {
  return value.length === CEP_LENGTH && onlyDigits(value) === value;
}

function isLeapYear(year: number): boolean {
  return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
}

function isRealDate(year: number, month: number, day: number): boolean {
  if (month < 1 || month > 12 || day < 1) return false;
  const lastDay =
    month === 2 ? (isLeapYear(year) ? 29 : 28) : DAYS_IN_MONTH[month - 1];
  return day <= lastDay;
}

export function isCalendarDate(value: string): boolean {
  const match = CALENDAR_DATE.exec(value);
  if (!match) return false;
  const [, year, month, day] = match;
  return isRealDate(Number(year), Number(month), Number(day));
}

export function parseBrazilianDate(text: string): string | null {
  const match = BRAZILIAN_DATE.exec(text);
  if (!match) return null;
  const [, day, month, year] = match;
  if (!isRealDate(Number(year), Number(month), Number(day))) return null;
  return `${year}-${month}-${day}`;
}
