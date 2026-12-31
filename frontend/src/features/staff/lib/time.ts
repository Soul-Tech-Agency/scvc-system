import { TZDate } from "@date-fns/tz";

import { TIME_ZONE, formatCalendarDate, formatTime, toCalendarDate } from "@/lib/formatters";
import { MONTH_NAMES, monthEnd, spokenMonth } from "@/lib/month";

import type { Closing, DisregardedPunch, Pair, SheetDay } from "../api/time-clock";

export type Mark = "adjusted" | "disregarded" | "long" | "incomplete" | "in_progress" | "to_check";

export const MARK_ORDER: readonly Mark[] = ["long", "incomplete", "to_check", "in_progress", "adjusted", "disregarded"];

export const TO_CHECK_MARKS: ReadonlySet<Mark> = new Set(["long", "incomplete", "to_check"]);

const SHORT_WEEKDAYS = ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"];
const LONG_WEEKDAYS = ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];

function utcOf(date: string): Date {
  const [year, month, day] = date.split("-").map(Number);
  return new Date(Date.UTC(year, month - 1, day));
}

function isoOf(date: Date): string {
  return date.toISOString().slice(0, 10);
}

export function todayIn(now: string | number | Date = Date.now()): string {
  return toCalendarDate(new Date(now));
}

export function addDays(date: string, days: number): string {
  const next = utcOf(date);
  next.setUTCDate(next.getUTCDate() + days);
  return isoOf(next);
}

export function daysOfMonth(month: string): string[] {
  const first = `${month}-01`;
  const days: string[] = [];
  for (let day = first; day.startsWith(month); day = addDays(day, 1)) days.push(day);
  return days;
}

export function weekdayShort(date: string): string {
  return SHORT_WEEKDAYS[utcOf(date).getUTCDay()];
}

export function weekdayLong(date: string): string {
  return LONG_WEEKDAYS[utcOf(date).getUTCDay()];
}

export function dayLabel(date: string): string {
  return `${date.slice(8, 10)} ${weekdayShort(date)}`;
}

export function longDate(date: string): string {
  return `${weekdayLong(date)}, ${formatCalendarDate(date)}`;
}

export function spokenDay(date: string): string {
  const [, month, day] = date.split("-").map(Number);
  return `${day} de ${MONTH_NAMES[month - 1]}, ${weekdayLong(date)}`;
}

export function instantDate(at: string): string {
  return toCalendarDate(new Date(at));
}

export function brasiliaInstant(date: string, time: string): string {
  const [year, month, day] = date.split("-").map(Number);
  const [hours, minutes] = time.split(":").map(Number);
  return new TZDate(year, month - 1, day, hours, minutes, TIME_ZONE).toISOString();
}

export type OpenStyle = "dash" | "ellipsis" | "print";
export type NextDayStyle = "date" | "plus";

const OPEN_TEXT: Readonly<Record<OpenStyle, string>> = { dash: "—", ellipsis: "…", print: "sem saída" };

export function pairText(
  pair: Pair,
  { open = "dash", nextDay = "date", star = false }: { open?: OpenStyle; nextDay?: NextDayStyle; star?: boolean } = {},
): string {
  const mark = (adjusted: boolean) => (star && adjusted ? "*" : "");
  const entry = `${formatTime(pair.entrada.at)}${mark(pair.entrada.adjusted)}`;
  if (pair.without_entrada) return `${open === "print" ? "sem entrada" : "—"} → ${entry}`;
  if (!pair.saida) return `${entry} → ${OPEN_TEXT[open]}`;
  const exit = `${formatTime(pair.saida.at)}${mark(pair.saida.adjusted)}`;
  const exitDay = instantDate(pair.saida.at);
  if (exitDay === instantDate(pair.entrada.at)) return `${entry} → ${exit}`;
  const suffix = nextDay === "plus" ? "(+1)" : `(${formatCalendarDate(exitDay).slice(0, 5)})`;
  return `${entry} → ${exit} ${suffix}`;
}

export function spokenPair(pair: Pair): string {
  if (pair.without_entrada) return `Saída às ${formatTime(pair.entrada.at)}, sem entrada`;
  const entry = `Entrada às ${formatTime(pair.entrada.at)}`;
  return pair.saida ? `${entry}, saída às ${formatTime(pair.saida.at)}` : `${entry}, sem saída`;
}

export function marksOf(day: { pairs: readonly Pair[]; disregarded: readonly DisregardedPunch[]; incomplete?: boolean }): Mark[] {
  const found = new Set<Mark>();
  for (const pair of day.pairs) {
    if (pair.long) found.add("long");
    if (pair.incomplete) found.add("incomplete");
    if (pair.in_progress) found.add("in_progress");
    if (pair.entrada.to_check || pair.saida?.to_check) found.add("to_check");
    if (pair.entrada.adjusted || pair.saida?.adjusted) found.add("adjusted");
  }
  if (day.incomplete) found.add("incomplete");
  if (day.disregarded.length > 0) found.add("disregarded");
  return MARK_ORDER.filter((mark) => found.has(mark));
}

export type PunchRole = "entrada" | "saida";

export const ROLE_LABELS: Readonly<Record<PunchRole, string>> = { entrada: "Entrada", saida: "Saída" };

export function firstRole(pair: Pair): PunchRole {
  return pair.without_entrada ? "saida" : "entrada";
}

export function punchRoles(pairs: readonly Pair[]): Map<string, PunchRole> {
  const roles = new Map<string, PunchRole>();
  for (const pair of pairs) {
    roles.set(pair.entrada.punch_id, firstRole(pair));
    if (pair.saida) roles.set(pair.saida.punch_id, "saida");
  }
  return roles;
}

export function isClosed(closing: Closing | null | undefined): closing is Closing {
  return closing != null && closing.reopened_at === null;
}

export function monthEnded(month: string, serverTime: string): boolean {
  return todayIn(serverTime) > monthEnd(month);
}

export function closedMonthText(month: string): string {
  return `O mês de ${spokenMonth(month)} está fechado. Para ajustar, o dono precisa reabrir o mês.`;
}

export type DatedPair = { date: string; pair: Pair };

export type ClosingChecks = { missing: string[]; longDays: string[]; longNights: DatedPair[]; rolesToCheck: number; roleDays: string[] };

function crossesMidnight(pair: Pair): boolean {
  return pair.saida !== null && instantDate(pair.saida.at) !== instantDate(pair.entrada.at);
}

export function closingChecks(days: readonly SheetDay[]): ClosingChecks {
  const pairs = days.flatMap((day) => day.pairs.map((pair) => ({ date: day.date, pair })));
  const datesOf = (found: DatedPair[]) => [...new Set(found.map(({ date }) => date))];
  return {
    missing: datesOf(pairs.filter(({ pair }) => pair.saida === null)),
    longDays: datesOf(pairs.filter(({ pair }) => pair.long && !crossesMidnight(pair))),
    longNights: pairs.filter(({ pair }) => pair.long && crossesMidnight(pair)),
    rolesToCheck: pairs.flatMap(({ pair }) => [pair.entrada, pair.saida]).filter((mark) => mark?.to_check).length,
    roleDays: datesOf(pairs.filter(({ pair }) => pair.entrada.to_check || pair.saida?.to_check)),
  };
}

export function dayPunchIds(day: { pairs: readonly Pair[]; disregarded: readonly DisregardedPunch[] }): Set<string> {
  return new Set([...punchRoles(day.pairs).keys(), ...day.disregarded.map((punch) => punch.punch_id)]);
}

export function hasPunches(day: { pairs: readonly Pair[]; disregarded: readonly DisregardedPunch[] } | undefined): boolean {
  return day !== undefined && (day.pairs.length > 0 || day.disregarded.length > 0);
}
