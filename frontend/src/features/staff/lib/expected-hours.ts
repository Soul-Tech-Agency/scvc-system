import type { AbsenceKind } from "../api/time-clock";

export const WEEKDAYS = ["Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado", "Domingo"] as const;
export const DAY_MINUTES = 24 * 60;

export const ABSENCE_KINDS = ["vacation", "day_off", "justified_absence", "absence"] as const satisfies readonly AbsenceKind[];

export const ABSENCE_LABELS: Readonly<Record<AbsenceKind, string>> = {
  vacation: "Férias",
  day_off: "Folga",
  justified_absence: "Falta justificada",
  absence: "Falta",
};

const HOURS = /^(\d{1,2})(?:[h:]?(\d{2})|[h:])?$/i;

export function parseHours(text: string): number | null {
  const match = HOURS.exec(text.trim());
  const minutes = Number(match?.[2] ?? 0);
  return match && minutes < 60 ? Number(match[1]) * 60 + minutes : null;
}
