import { EMPTY_VALUE, formatCalendarDate, formatTime } from "@/lib/formatters";
import { formatDecimalString } from "@/lib/number-text";

import type { ShiftPeriod, ShiftSummary } from "../api/shifts";

export const TEXT_MAX = 200;
export const DEFAULT_TEMPERATURE_NAMES = ["Temperatura 1", "Temperatura 2", "Temperatura 3"] as const;

export const PERIOD_LABELS: Readonly<Record<ShiftPeriod, string>> = { day: "Dia", night: "Noite" };

export const IN_PROGRESS = "Em andamento";
export const REMOVED_DRYER = "Secador removido";
export const REMOVED_PERSON = "Pessoa removida";
export const REMOVED_SILO = "Silo removido";
export const READ_ONLY_TEXT = "Você pode ver estes dados, mas não pode alterá-los.";
export const NETWORK_TOAST = "Sem conexão com o servidor. Confira a internet e tente de novo.";

export function oneDecimal(value: string): string {
  return formatDecimalString(value, { minDecimals: 1, maxDecimals: 1 });
}

export function formatMoisture(value: string | null | undefined): string {
  return value == null ? EMPTY_VALUE : `${oneDecimal(value)}%`;
}

export function formatTemperature(value: string | null | undefined): string {
  return value == null ? EMPTY_VALUE : `${oneDecimal(value)} °C`;
}

export function formatPoints(value: string | null | undefined): string {
  return value == null ? EMPTY_VALUE : oneDecimal(value);
}

export function temperatureNames(names: readonly string[] | null | undefined): readonly string[] {
  return DEFAULT_TEMPERATURE_NAMES.map((fallback, index) => names?.[index] || fallback);
}

export function shiftWindowText(shift: Pick<ShiftSummary, "period" | "starts_at" | "ends_at">): string {
  const window = `${formatTime(shift.starts_at)} às ${formatTime(shift.ends_at)}`;
  return shift.period === "night" ? `${window} do dia seguinte` : window;
}

export function shiftTitle(shift: Pick<ShiftSummary, "period" | "date">): string {
  return `${PERIOD_LABELS[shift.period]} de ${formatCalendarDate(shift.date)}`;
}

export function isInProgress(shift: Pick<ShiftSummary, "starts_at" | "ends_at">, now: number): boolean {
  return Date.parse(shift.starts_at) <= now && now < Date.parse(shift.ends_at);
}

export function readingCountText(count: number): string {
  return count === 1 ? "1 leitura" : `${count} leituras`;
}
