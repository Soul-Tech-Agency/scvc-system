import { formatCalendarDate, formatMoney, MINUS_SIGN } from "@/lib/formatters";
import { addMonths, isYearMonth, monthEnd, spokenMonth, yearMonthParts } from "@/lib/month";
import { isCalendarDate } from "@/lib/validators";

export const EXPENSE_PERIOD_KINDS = ["mes", "trimestre", "ano", "datas"] as const;
export type ExpensePeriodKind = (typeof EXPENSE_PERIOD_KINDS)[number];

export const EXPENSE_PERIOD_KIND_LABELS: Record<ExpensePeriodKind, string> = {
  mes: "Mês",
  trimestre: "Trimestre",
  ano: "Ano",
  datas: "Datas",
};

export const MAX_RANGE_DAYS = 366;
export const RANGE_ORDER_ERROR = "A data final não pode ser antes da inicial.";
export const RANGE_LENGTH_ERROR = "Escolha um período de até um ano.";

export type ExpensePeriod =
  | { kind: "mes"; month: string }
  | { kind: "trimestre"; year: number; quarter: number }
  | { kind: "ano"; year: number }
  | { kind: "datas"; from: string; to: string };

export type DateRange = { from: string; to: string };

export type ExpensePeriodParams = {
  periodo: string | null;
  mes: string | null;
  trimestre: string | null;
  ano: string | null;
  de: string | null;
  ate: string | null;
};

const QUARTER = /^(\d{4})-([1-4])$/;
const YEAR = /^\d{4}$/;
const DAY_MS = 86_400_000;

export function lastClosedMonth(today: string): string {
  return addMonths(today.slice(0, 7), -1);
}

export function defaultExpensePeriod(today: string): ExpensePeriod {
  return { kind: "mes", month: lastClosedMonth(today) };
}

function quarterOf(month: string): { year: number; quarter: number } {
  const { year, month: number } = yearMonthParts(month);
  return { year, quarter: Math.ceil(number / 3) };
}

function quarterStartMonth(year: number, quarter: number): string {
  return `${year}-${String((quarter - 1) * 3 + 1).padStart(2, "0")}`;
}

export function daysInRange(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / DAY_MS) + 1;
}

export function rangeError(from: string, to: string): string | null {
  if (to < from) return RANGE_ORDER_ERROR;
  if (daysInRange(from, to) > MAX_RANGE_DAYS) return RANGE_LENGTH_ERROR;
  return null;
}

export function parseExpensePeriod(params: ExpensePeriodParams): ExpensePeriod | null {
  switch (params.periodo) {
    case "mes":
      return isYearMonth(params.mes) ? { kind: "mes", month: params.mes } : null;
    case "trimestre": {
      const match = params.trimestre ? QUARTER.exec(params.trimestre) : null;
      return match ? { kind: "trimestre", year: Number(match[1]), quarter: Number(match[2]) } : null;
    }
    case "ano":
      return params.ano && YEAR.test(params.ano) ? { kind: "ano", year: Number(params.ano) } : null;
    case "datas": {
      const { de, ate } = params;
      if (!de || !ate || !isCalendarDate(de) || !isCalendarDate(ate)) return null;
      return rangeError(de, ate) ? null : { kind: "datas", from: de, to: ate };
    }
    default:
      return null;
  }
}

export function expensePeriodParams(period: ExpensePeriod): ExpensePeriodParams {
  const empty = { mes: null, trimestre: null, ano: null, de: null, ate: null };
  switch (period.kind) {
    case "mes":
      return { ...empty, periodo: "mes", mes: period.month };
    case "trimestre":
      return { ...empty, periodo: "trimestre", trimestre: `${period.year}-${period.quarter}` };
    case "ano":
      return { ...empty, periodo: "ano", ano: String(period.year) };
    case "datas":
      return { ...empty, periodo: "datas", de: period.from, ate: period.to };
  }
}

export function expensePeriodRange(period: ExpensePeriod): DateRange {
  switch (period.kind) {
    case "mes":
      return { from: `${period.month}-01`, to: monthEnd(period.month) };
    case "trimestre": {
      const start = quarterStartMonth(period.year, period.quarter);
      return { from: `${start}-01`, to: monthEnd(addMonths(start, 2)) };
    }
    case "ano":
      return { from: `${period.year}-01-01`, to: `${period.year}-12-31` };
    case "datas":
      return { from: period.from, to: period.to };
  }
}

export function quarterLabel(year: number, quarter: number): string {
  return `${quarter}º trimestre de ${year}`;
}

export function expensePeriodLabel(period: ExpensePeriod): string {
  switch (period.kind) {
    case "mes":
      return spokenMonth(period.month);
    case "trimestre":
      return quarterLabel(period.year, period.quarter);
    case "ano":
      return String(period.year);
    case "datas":
      return `${formatCalendarDate(period.from)} a ${formatCalendarDate(period.to)}`;
  }
}

export function periodOfKind(kind: ExpensePeriodKind, range: DateRange): ExpensePeriod {
  const month = range.from.slice(0, 7);
  switch (kind) {
    case "mes":
      return { kind, month };
    case "trimestre":
      return { kind, ...quarterOf(month) };
    case "ano":
      return { kind, year: yearMonthParts(month).year };
    case "datas":
      return { kind, from: range.from, to: range.to };
  }
}

export function stepExpensePeriod(period: ExpensePeriod, step: -1 | 1): ExpensePeriod {
  switch (period.kind) {
    case "mes":
      return { kind: "mes", month: addMonths(period.month, step) };
    case "trimestre": {
      const index = period.year * 4 + (period.quarter - 1) + step;
      return { kind: "trimestre", year: Math.floor(index / 4), quarter: (index % 4) + 1 };
    }
    case "ano":
      return { kind: "ano", year: period.year + step };
    case "datas":
      return period;
  }
}

export function isCurrentOrLater(period: ExpensePeriod, today: string): boolean {
  return expensePeriodRange(period).to >= today;
}

export function recentQuarters(today: string, count = 12): { year: number; quarter: number }[] {
  const current = quarterOf(today.slice(0, 7));
  return Array.from({ length: count }, (_, index) => {
    const step = current.year * 4 + (current.quarter - 1) - index;
    return { year: Math.floor(step / 4), quarter: (step % 4) + 1 };
  });
}

export function recentYears(today: string, count = 10): number[] {
  const current = Number(today.slice(0, 4));
  return Array.from({ length: count }, (_, index) => current - index);
}

function isMonthStart(date: string): boolean {
  return date.endsWith("-01");
}

export function rangeLabel(range: DateRange, { short = false } = {}): string {
  const { from, to } = range;
  if (isMonthStart(from)) {
    const month = from.slice(0, 7);
    if (to === monthEnd(month)) return spokenMonth(month);
    const { month: number, year } = yearMonthParts(month);
    if ((number - 1) % 3 === 0 && to === monthEnd(addMonths(month, 2))) {
      return quarterLabel(year, Math.ceil(number / 3));
    }
    if (number === 1 && to === `${year}-12-31`) return String(year);
  }
  if (short && from.slice(0, 4) === to.slice(0, 4)) {
    return `${formatCalendarDate(from).slice(0, 5)} a ${formatCalendarDate(to)}`;
  }
  return `${formatCalendarDate(from)} a ${formatCalendarDate(to)}`;
}

export function sameRange(a: DateRange, b: DateRange): boolean {
  return a.from === b.from && a.to === b.to;
}

export function formatChangePercent(current: number, base: number): string {
  if (base === 0) return "—";
  const tenths = Math.round(((current - base) * 1000) / base);
  const text = `${Math.floor(Math.abs(tenths) / 10)},${Math.abs(tenths) % 10}%`;
  if (tenths > 0) return `+${text}`;
  if (tenths < 0) return `${MINUS_SIGN}${text}`;
  return current >= base ? `+${text}` : `${MINUS_SIGN}${text}`;
}

export function formatShare(part: number, total: number): string {
  if (total === 0) return "—";
  const tenths = Math.round((part * 1000) / total);
  return `${Math.floor(tenths / 10)},${tenths % 10}%`;
}

export function formatSignedMoney(cents: number): string {
  if (cents > 0) return `+${formatMoney(cents)}`;
  return formatMoney(cents);
}

export type ChangeDirection = "up" | "down" | "same";

export function changeDirection(current: number, base: number): ChangeDirection {
  if (current > base) return "up";
  if (current < base) return "down";
  return "same";
}

export function changeSentence(current: number, base: number, name: string): string {
  const direction = changeDirection(current, base);
  if (direction === "same") return `= Igual a ${name} (${formatMoney(base)})`;
  const difference = formatMoney(Math.abs(current - base));
  if (base === 0) return `↑ ${difference} a mais que ${name}, que não teve gastos (—)`;
  const words = direction === "up" ? "a mais que" : "a menos que";
  const arrow = direction === "up" ? "↑" : "↓";
  return `${arrow} ${difference} ${words} ${name} (${formatChangePercent(current, base)})`;
}

export function shortChangeSentence(current: number, base: number, name: string): string {
  const direction = changeDirection(current, base);
  if (direction === "same") return `= igual a ${name}`;
  const arrow = direction === "up" ? "↑" : "↓";
  const percent = formatChangePercent(current, base).replace(/^[+−]/, "");
  return `${arrow} ${percent} que ${name}`;
}

export type BarLine = { key: string; name: string; paid: number };

export const OTHER_CATEGORIES = "Outras categorias";
export const TOP_LINES = 5;

export function topLines(lines: readonly BarLine[]): BarLine[] {
  const sorted = lines
    .filter((line) => line.paid !== 0)
    .sort((a, b) => b.paid - a.paid || a.name.localeCompare(b.name, "pt-BR"));
  if (sorted.length <= TOP_LINES) return sorted;
  const rest = sorted.slice(TOP_LINES).reduce((sum, line) => sum + line.paid, 0);
  return [...sorted.slice(0, TOP_LINES), { key: "others", name: OTHER_CATEGORIES, paid: rest }];
}

export function stepTargetLabel(period: ExpensePeriod, step: -1 | 1): string {
  return expensePeriodLabel(stepExpensePeriod(period, step));
}

const SHORT_MONTHS = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];

export function compactRangeLabel(range: DateRange): string {
  const month = range.from.slice(0, 7);
  if (isMonthStart(range.from) && range.to === monthEnd(month)) {
    const { year, month: number } = yearMonthParts(month);
    return `${SHORT_MONTHS[number - 1]}/${String(year).slice(2)}`;
  }
  return rangeLabel(range, { short: true });
}

export function formatAmount(cents: number): string {
  return formatMoney(Math.abs(cents)).replace(/^R\$\s/, "");
}

export function formatSignedAmount(cents: number): string {
  if (cents > 0) return `+${formatAmount(cents)}`;
  if (cents < 0) return `${MINUS_SIGN}${formatAmount(cents)}`;
  return formatAmount(0);
}

export function expensePeriodQuery(period: ExpensePeriod): string {
  const { periodo, ...unit } = expensePeriodParams(period);
  const query = new URLSearchParams(periodo ? { periodo } : {});
  for (const [key, value] of Object.entries(unit)) {
    if (value !== null) query.set(key, value);
  }
  return query.toString();
}
