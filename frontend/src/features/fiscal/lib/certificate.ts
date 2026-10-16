import { toCalendarDate } from "@/lib/formatters";

export const CERTIFICATE_WARNING_DAYS = 30;
const DAY_MS = 86_400_000;

export type CertificateState =
  | { kind: "valid"; label: string }
  | { kind: "expiring"; label: string; days: number }
  | { kind: "expired"; label: string };

function calendarDays(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / DAY_MS);
}

export function certificateState(expiresAt: string, now: number): CertificateState {
  if (now >= Date.parse(expiresAt)) return { kind: "expired", label: "Vencido" };
  const days = calendarDays(toCalendarDate(new Date(now)), toCalendarDate(new Date(expiresAt)));
  if (days > CERTIFICATE_WARNING_DAYS) return { kind: "valid", label: "Válido" };
  if (days <= 0) return { kind: "expiring", label: "Vence hoje", days: 0 };
  if (days === 1) return { kind: "expiring", label: "Vence amanhã", days };
  return { kind: "expiring", label: `Vence em ${days} dias`, days };
}
