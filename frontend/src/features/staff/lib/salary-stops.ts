import { addMonths } from "@/lib/month";

import type { SalaryLaunch, SalaryStop } from "../api/salary";
import { monthText, situationOf } from "./salary";

export function stopText(stop: SalaryStop): string {
  if (stop.last_month === null) return `Salário parado a partir de ${monthText(stop.first_month)}. Motivo: ${stop.reason}`;
  if (stop.last_month === stop.first_month) return `Salário de ${monthText(stop.first_month)} parado. Motivo: ${stop.reason}`;
  return `Salário parado de ${monthText(stop.first_month)} a ${monthText(stop.last_month)}. Motivo: ${stop.reason}`;
}

export function isStoppedOnwards(stops: SalaryStop[]): boolean {
  return stops.some((stop) => stop.last_month === null);
}

export function canResume(stops: SalaryStop[], currentMonth: string): boolean {
  const oldest = addMonths(currentMonth, -1);
  return stops.some((stop) => stop.last_month === null || stop.last_month >= oldest);
}

const LEAVING = new Set(["pending", "failed", "open", "overdue"]);

export function leavingMonths(
  launches: SalaryLaunch[],
  { month, onlyThisMonth, today }: { month: string; onlyThisMonth: boolean; today: string },
): SalaryLaunch[] {
  return launches
    .filter((launch) => (onlyThisMonth ? launch.reference_month === month : launch.reference_month >= month))
    .filter((launch) => LEAVING.has(situationOf(launch, today).kind))
    .sort((left, right) => left.reference_month.localeCompare(right.reference_month));
}
