import type { components } from "@/lib/api/schema";

import { monthText } from "./salary";

export type PreviousMonth = components["schemas"]["PreviousMonthData"];

export const UNANSWERED_CODE = "previous_month_unanswered";
export const PREVIEW_FAILED_CODE = "salary_preview_failed";
export const PREVIEW_FAILED_TEXT = "Não foi possível conferir se há salário já vencido.";

export function severalMonths(month: PreviousMonth): boolean {
  return month.since_reference_month !== month.reference_month;
}

export function previousMonthQuestion(month: PreviousMonth): string {
  return severalMonths(month)
    ? `Os salários de ${monthText(month.since_reference_month)} a ${monthText(month.reference_month)} já foram pagos?`
    : `O salário de ${monthText(month.reference_month)} já foi pago?`;
}
