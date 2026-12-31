import { applyPattern, onlyDigits } from "@/lib/masks";
import { toCalendarDate } from "@/lib/formatters";

export const MONTH_PLACEHOLDER = "mm/aaaa";

export const MONTH_MESSAGES = {
  required: "Informe o mês.",
  invalid: "Mês inválido. Use mm/aaaa.",
};

export const MONTH_NAMES = [
  "janeiro",
  "fevereiro",
  "março",
  "abril",
  "maio",
  "junho",
  "julho",
  "agosto",
  "setembro",
  "outubro",
  "novembro",
  "dezembro",
] as const;

export const MONTH_SHORT_NAMES = [
  "Jan",
  "Fev",
  "Mar",
  "Abr",
  "Mai",
  "Jun",
  "Jul",
  "Ago",
  "Set",
  "Out",
  "Nov",
  "Dez",
] as const;

const YEAR_MONTH = /^(\d{4})-(0[1-9]|1[0-2])$/;
const MONTH_LENGTH = 6;
const MONTH_PATTERN = "##/####";

export function maskMonth(value: string): string {
  return applyPattern(onlyDigits(value).slice(0, MONTH_LENGTH), MONTH_PATTERN);
}

export function isYearMonth(value: string | null | undefined): value is string {
  return typeof value === "string" && YEAR_MONTH.test(value);
}

export function parseBrazilianMonth(text: string): string | null {
  const match = /^(\d{2})\/(\d{4})$/.exec(text.trim());
  if (!match) return null;
  const value = `${match[2]}-${match[1]}`;
  return isYearMonth(value) ? value : null;
}

export function yearMonthParts(value: string): { year: number; month: number } {
  const [year, month] = value.split("-").map(Number);
  return { year, month };
}

export function toYearMonth(year: number, month: number): string {
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}`;
}

export function formatYearMonth(value: string | null | undefined): string {
  if (!isYearMonth(value)) return value ?? "";
  const { year, month } = yearMonthParts(value);
  return `${String(month).padStart(2, "0")}/${year}`;
}

export function closedMonthText(month: string): string {
  return `O mês ${formatYearMonth(month)} está fechado. Um dono precisa reabrir o mês.`;
}

export function spokenMonth(value: string): string {
  const { year, month } = yearMonthParts(value);
  return `${MONTH_NAMES[month - 1]} de ${year}`;
}

export function monthTitle(value: string): string {
  const text = spokenMonth(value);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function monthEnd(value: string): string {
  const { year, month } = yearMonthParts(value);
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return `${value}-${String(last).padStart(2, "0")}`;
}

export function addMonths(value: string, months: number): string {
  const { year, month } = yearMonthParts(value);
  const index = year * 12 + (month - 1) + months;
  return toYearMonth(Math.floor(index / 12), (index % 12) + 1);
}

export function currentMonthInBrasilia(now: Date = new Date()): string {
  return toCalendarDate(now).slice(0, 7);
}

export function monthInputText(value: string): string {
  return isYearMonth(value) ? formatYearMonth(value) : value;
}
