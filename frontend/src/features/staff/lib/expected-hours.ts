import { formatCalendarDate, formatDuration } from "@/lib/formatters";
import { monthEnd, monthTitle } from "@/lib/month";

import type { Absence, AbsenceKind, DaySituation, SheetDay, SituationDays, TimeSheet } from "../api/time-clock";

export const WEEKDAYS = ["Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado", "Domingo"] as const;
export const DAY_MINUTES = 24 * 60;

export const ABSENCE_KINDS = ["vacation", "day_off", "justified_absence", "absence"] as const satisfies readonly AbsenceKind[];

export const ABSENCE_LABELS: Readonly<Record<AbsenceKind, string>> = {
  vacation: "Férias",
  day_off: "Folga",
  justified_absence: "Falta justificada",
  absence: "Falta",
};

export const SITUATION_LABELS: Readonly<Record<DaySituation, string>> = {
  ...ABSENCE_LABELS,
  holiday: "Feriado",
  missing: "Sem marcação",
};

const COUNTED: Readonly<Record<DaySituation, readonly [one: string, many: string]>> = {
  holiday: ["feriado", "feriados"],
  day_off: ["folga", "folgas"],
  vacation: ["dia de férias", "dias de férias"],
  justified_absence: ["falta justificada", "faltas justificadas"],
  absence: ["falta", "faltas"],
  missing: ["dia sem marcação", "dias sem marcação"],
};

export const DIFFERENCE_NOTE =
  "A diferença é só a conta entre o previsto e o trabalhado. Não é hora extra nem banco de horas, e não muda nenhum pagamento.";

const HOURS = /^(\d{1,2})(?:[h:]?(\d{2})|[h:])?$/i;

export function parseHours(text: string): number | null {
  const match = HOURS.exec(text.trim());
  const minutes = Number(match?.[2] ?? 0);
  return match && minutes < 60 ? Number(match[1]) * 60 + minutes : null;
}

export function shortDate(date: string): string {
  return formatCalendarDate(date).slice(0, 5);
}

export function hasExpectedHours(days: readonly SheetDay[]): boolean {
  return days.some((day) => day.expected_minutes != null);
}

export function explanationOf({ situation }: { situation?: DaySituation | null }): DaySituation | null {
  return situation && situation !== "missing" ? situation : null;
}

export function differenceText(minutes: number): string {
  return `${minutes > 0 ? "+" : ""}${formatDuration(minutes)}`;
}

export function spokenDifference(minutes: number): string {
  if (minutes === 0) return "nenhuma";
  const total = Math.abs(minutes);
  const hours = Math.trunc(total / 60);
  const rest = total % 60;
  const parts = [
    hours > 0 ? `${hours} ${hours === 1 ? "hora" : "horas"}` : "",
    rest > 0 ? `${rest} ${rest === 1 ? "minuto" : "minutos"}` : "",
  ];
  return `${parts.filter(Boolean).join(" e ")} a ${minutes > 0 ? "mais" : "menos"}`;
}

export function countsText(situations: readonly SituationDays[]): string {
  return situations.map(({ situation, days }) => `${days} ${COUNTED[situation][days === 1 ? 0 : 1]}`).join(", ");
}

export function periodText(month: string, from: string, until: string): string {
  return from === `${month}-01` ? `até ${shortDate(until)}` : `de ${shortDate(from)} até ${shortDate(until)}`;
}

export function comparedPeriod(month: string, from: string, until: string): string {
  const name = monthTitle(month).split(" de ")[0];
  const whole = from === `${month}-01` && until === monthEnd(month);
  return whole ? name : `${name}, ${periodText(month, from, until)}`;
}

export function spokenTotals(sheet: Pick<TimeSheet, "totals">): string {
  const hours = sheet.totals?.hours;
  if (!hours) return "";
  return `, previsto ${formatDuration(hours.expected_minutes)}, diferença ${spokenDifference(hours.difference_minutes)}`;
}

export function absenceText({ kind, starts_on, ends_on }: Absence): string {
  const name = ABSENCE_LABELS[kind];
  return starts_on === ends_on
    ? `${name} em ${shortDate(starts_on)}`
    : `${name} de ${shortDate(starts_on)} a ${shortDate(ends_on)}`;
}

export function removalText(absence: Absence): string {
  const whole = absence.starts_on === absence.ends_on ? "" : " O período inteiro é removido.";
  return `${absenceText(absence)}.${whole} Para mudar, registre de novo.`;
}

export function comingAbsences(sheets: readonly (TimeSheet | undefined)[], today: string): Absence[] {
  const ahead = sheets.flatMap((sheet) => sheet?.absences ?? []).filter(({ ends_on }) => ends_on > today);
  return [...new Map(ahead.map((absence) => [absence.id, absence])).values()];
}

const LISTED_DATES = 8;

export function unexplainedText(days: readonly SheetDay[]): string | null {
  const dates = days.filter((day) => day.situation === "missing").map((day) => shortDate(day.date));
  if (dates.length === 0) return null;
  const others = dates.length - LISTED_DATES;
  return `Sem marcação e sem ausência registrada: ${dates.slice(0, LISTED_DATES).join(", ")}${others > 0 ? ` e mais ${others}` : ""}. A folha fecha assim.`;
}
