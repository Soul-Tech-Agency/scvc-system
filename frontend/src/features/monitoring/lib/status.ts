import { tz } from "@date-fns/tz";
import { format, parseISO } from "date-fns";

import { TIME_ZONE } from "@/lib/formatters";

import type { CameraStatus } from "../api/cameras";

const inSaoPaulo = tz(TIME_ZONE);
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export type CameraState = "online" | "offline" | "unknown";

export function cameraState(status: CameraStatus): CameraState {
  if (status.state === "online" || status.state === "offline") return status.state;
  return "unknown";
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

function elapsedParts(since: string, now: number) {
  const elapsed = Math.max(0, now - parseISO(since).getTime());
  return {
    elapsed,
    days: Math.floor(elapsed / DAY),
    hours: Math.floor(elapsed / HOUR),
    minutes: Math.floor((elapsed % HOUR) / MINUTE),
  };
}

export function formatElapsed(since: string, now: number): string {
  const { elapsed, days, hours, minutes } = elapsedParts(since, now);
  if (elapsed < MINUTE) return "menos de 1 min";
  if (elapsed < HOUR) return `${minutes} min`;
  if (elapsed < DAY) return minutes === 0 ? `${hours} h` : `${hours} h ${minutes} min`;
  return days === 1 ? "1 dia" : `${days} dias`;
}

export function spokenElapsed(since: string, now: number): string {
  const { elapsed, days, hours, minutes } = elapsedParts(since, now);
  if (elapsed < MINUTE) return "menos de 1 minuto";
  if (elapsed < HOUR) return plural(minutes, "minuto", "minutos");
  if (elapsed < DAY) {
    const hourText = plural(hours, "hora", "horas");
    return minutes === 0 ? hourText : `${hourText} e ${plural(minutes, "minuto", "minutos")}`;
  }
  return plural(days, "dia", "dias");
}

function inBrasilia(value: string | number, pattern: string): string {
  return format(typeof value === "string" ? parseISO(value) : value, pattern, { in: inSaoPaulo });
}

function onlineSince(since: string, now: number): string {
  const sameDay = inBrasilia(since, "yyyy-MM-dd") === inBrasilia(now, "yyyy-MM-dd");
  return sameDay ? inBrasilia(since, "HH:mm") : `${inBrasilia(since, "dd/MM")} às ${inBrasilia(since, "HH:mm")}`;
}

export function statusLine(status: CameraStatus, now: number): string | null {
  const state = cameraState(status);
  if (state === "online") return status.since ? `Online desde ${onlineSince(status.since, now)}` : null;
  if (state === "offline") return status.since ? `Offline há ${formatElapsed(status.since, now)}` : "Ainda não conectou.";
  return null;
}

export function spokenStatus(status: CameraStatus, now: number): string {
  const state = cameraState(status);
  if (state === "online") return status.since ? `Online, desde ${onlineSince(status.since, now)}` : "Online";
  if (state === "offline") {
    return status.since ? `Offline há ${spokenElapsed(status.since, now)}` : "Offline. Ainda não conectou.";
  }
  return "Status desconhecido";
}

export function detailStatus(status: CameraStatus): string | null {
  const state = cameraState(status);
  if (state === "unknown") return null;
  if (!status.since) return "Nunca conectou";
  const when = `${inBrasilia(status.since, "dd/MM/yyyy")} às ${inBrasilia(status.since, "HH:mm")}`;
  return state === "online" ? `Online desde ${when}` : `Offline desde ${when}`;
}

export function rejectionTitle(occurredAt: string): string {
  return `Envio recusado em ${inBrasilia(occurredAt, "dd/MM")} às ${inBrasilia(occurredAt, "HH:mm")}`;
}

export function clockTime(value: number): string {
  return inBrasilia(value, "HH:mm");
}

export function codecLabel(codec: string): string {
  if (codec === "H264") return "H.264";
  if (codec === "H265") return "H.265";
  return codec;
}
