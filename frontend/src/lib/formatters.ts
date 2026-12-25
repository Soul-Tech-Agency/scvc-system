import { tz } from "@date-fns/tz";
import { format, parseISO } from "date-fns";

import { isPhoneContact, maskDocument, maskPhone, normalizeDocument } from "@/lib/masks";

export const EMPTY_VALUE = "—";
export const TIME_ZONE = "America/Sao_Paulo";
export const MINUS_SIGN = "−";
export const TOO_LARGE_VALUE_TEXT = "Valor muito grande";

const CALENDAR_DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const CPF_LENGTH = 11;

const currencyFormat = new Intl.NumberFormat("pt-BR", {
  style: "currency",
  currency: "BRL",
});
const countFormat = new Intl.NumberFormat("pt-BR");
const inSaoPaulo = tz(TIME_ZONE);

function assertInteger(value: number, what: string): void {
  if (!Number.isSafeInteger(value)) {
    throw new TypeError(`${what} must be an integer, got ${value}`);
  }
}

export function isBeyondSafeInteger(value: number): boolean {
  return Math.abs(value) > Number.MAX_SAFE_INTEGER;
}

export function decimalString(value: number, scale: number): `${number}` {
  assertInteger(value, "value");
  const divisor = 10 ** scale;
  const absolute = Math.abs(value);
  const whole = Math.trunc(absolute / divisor);
  if (scale === 0) return `${whole}`;
  const fraction = String(absolute % divisor).padStart(scale, "0");
  return `${whole}.${fraction}` as `${number}`;
}

export function formatMoney(cents: number | null | undefined): string {
  if (cents == null) return EMPTY_VALUE;
  if (isBeyondSafeInteger(cents)) return TOO_LARGE_VALUE_TEXT;
  assertInteger(cents, "cents");
  const formatted = currencyFormat.format(decimalString(cents, 2));
  return cents < 0 ? `${MINUS_SIGN}${formatted}` : formatted;
}

export function formatCount(value: number | null | undefined): string {
  if (value == null) return EMPTY_VALUE;
  assertInteger(value, "count");
  return countFormat.format(value);
}

function parseInstant(value: string): Date {
  if (CALENDAR_DATE.test(value)) {
    throw new RangeError(`A calendar date has no time: ${value}`);
  }
  const date = parseISO(value);
  if (Number.isNaN(date.getTime())) {
    throw new RangeError(`Invalid date-time: ${value}`);
  }
  return date;
}

function formatInstant(
  value: string | null | undefined,
  pattern: string,
): string {
  if (value == null) return EMPTY_VALUE;
  return format(parseInstant(value), pattern, { in: inSaoPaulo });
}

export function formatDate(value: string | null | undefined): string {
  if (value != null && CALENDAR_DATE.test(value)) {
    return formatCalendarDate(value);
  }
  return formatInstant(value, "dd/MM/yyyy");
}

export function formatTime(value: string | null | undefined): string {
  return formatInstant(value, "HH:mm");
}

export function formatDateTime(value: string | null | undefined): string {
  return formatInstant(value, "dd/MM/yyyy HH:mm");
}

export function formatDateTimeText(value: string | null | undefined): string {
  return formatInstant(value, "dd/MM/yyyy 'às' HH:mm");
}

export function formatDeadline(value: string): string {
  return formatInstant(value, "dd/MM 'às' HH:mm");
}

export function formatDateTimeSeconds(value: string | null | undefined): string {
  return formatInstant(value, "dd/MM/yyyy HH:mm:ss");
}

export function formatCalendarPeriod(
  startsOn: string | null | undefined,
  endsOn: string | null | undefined,
): string {
  if (startsOn == null || endsOn == null) return EMPTY_VALUE;
  return `${formatCalendarDate(startsOn)} a ${formatCalendarDate(endsOn)}`;
}

export function formatCalendarDate(value: string | null | undefined): string {
  if (value == null) return EMPTY_VALUE;
  const match = CALENDAR_DATE.exec(value);
  if (!match) {
    throw new RangeError(`Invalid calendar date: ${value}`);
  }
  const [, year, month, day] = match;
  return `${day}/${month}/${year}`;
}

export function toCalendarDate(instant: Date): string {
  return format(instant, "yyyy-MM-dd", { in: inSaoPaulo });
}

export function documentTypeLabel(value: string | null | undefined): "CPF" | "CNPJ" | "CPF/CNPJ" {
  if (!value) return "CPF/CNPJ";
  return normalizeDocument(value).length > CPF_LENGTH ? "CNPJ" : "CPF";
}

export function formatDocument(value: string | null | undefined): string {
  if (!value) return EMPTY_VALUE;
  return maskDocument(value);
}

export function formatPhone(value: string | null | undefined): string {
  if (!value) return EMPTY_VALUE;
  return maskPhone(value);
}

export function formatContact(contact: string): string {
  return isPhoneContact(contact) ? maskPhone(contact) : contact;
}

export function formatDuration(minutes: number | null | undefined): string {
  if (minutes == null) return EMPTY_VALUE;
  assertInteger(minutes, "minutes");
  const absolute = Math.abs(minutes);
  const hours = Math.trunc(absolute / 60);
  const rest = String(absolute % 60).padStart(2, "0");
  return `${minutes < 0 ? MINUS_SIGN : ""}${countFormat.format(hours)}h${rest}`;
}

const ELAPSED_MINUTE = 60_000;
const ELAPSED_HOUR = 60 * ELAPSED_MINUTE;
const ELAPSED_DAY = 24 * ELAPSED_HOUR;

export function formatElapsed(since: string, now: number): string {
  const elapsed = Math.max(0, now - parseISO(since).getTime());
  const days = Math.floor(elapsed / ELAPSED_DAY);
  const hours = Math.floor(elapsed / ELAPSED_HOUR);
  const minutes = Math.floor((elapsed % ELAPSED_HOUR) / ELAPSED_MINUTE);
  if (elapsed < ELAPSED_MINUTE) return "menos de 1 min";
  if (elapsed < ELAPSED_HOUR) return `${minutes} min`;
  if (elapsed < ELAPSED_DAY) return minutes === 0 ? `${hours} h` : `${hours} h ${minutes} min`;
  return days === 1 ? "1 dia" : `${days} dias`;
}
