import { formatDateTimeText, formatTime } from "@/lib/formatters";

import type { Adjustment, TimePunch } from "../api/time-clock";

export const REMOVED_MANAGER = "Gestor removido";

function who(adjustment: Adjustment): string {
  return adjustment.adjusted_by_name ?? REMOVED_MANAGER;
}

function when(adjustment: Adjustment): string {
  return formatDateTimeText(adjustment.created_at);
}

function newestFirst(punch: TimePunch): Adjustment[] {
  return [...punch.adjustments].sort((a, b) => b.created_at.localeCompare(a.created_at));
}

export function originalTime(punch: TimePunch): string {
  const changes = punch.adjustments
    .filter((adjustment) => adjustment.kind === "change" && adjustment.before)
    .sort((a, b) => a.created_at.localeCompare(b.created_at));
  return formatTime(changes[0]?.before ?? punch.punched_at);
}

export function disregardOf(punch: TimePunch): Adjustment | null {
  return punch.adjustments.find((adjustment) => adjustment.kind === "disregard") ?? null;
}

export function employeeLines(punch: TimePunch): string[] {
  return newestFirst(punch).flatMap((adjustment) => {
    const reason = `Motivo: ${adjustment.reason}`;
    if (adjustment.kind === "add") return [`Incluído por ${who(adjustment)} em ${when(adjustment)}. ${reason}.`];
    if (adjustment.kind === "change") {
      return [
        `Você marcou ${formatTime(adjustment.before)}; foi ajustado para ${formatTime(adjustment.after)} por ${who(adjustment)} em ${when(adjustment)}. ${reason}.`,
      ];
    }
    return [];
  });
}

export function managerLines(punch: TimePunch): string[] {
  const added = punch.adjustments.find((adjustment) => adjustment.kind === "add");
  const origin =
    punch.origin === "employee"
      ? `Marcada às ${originalTime(punch)} pelo funcionário.`
      : added
        ? null
        : "Incluída pelo gestor.";
  const lines = newestFirst(punch).map((adjustment) => {
    const reason = `Motivo: ${adjustment.reason}.`;
    if (adjustment.kind === "add") return `Incluída por ${who(adjustment)} em ${when(adjustment)}. ${reason}`;
    if (adjustment.kind === "disregard") return `Desconsiderada por ${who(adjustment)} em ${when(adjustment)}. ${reason}`;
    return `${formatTime(adjustment.before)} → ${formatTime(adjustment.after)} · ${who(adjustment)} · ${when(adjustment).replace(" às ", " ")}. ${reason}`;
  });
  return origin ? [origin, ...lines] : lines;
}
