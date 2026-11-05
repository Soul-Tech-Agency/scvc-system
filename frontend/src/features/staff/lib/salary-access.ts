import { useCan } from "@/lib/account/active-company-context";

/**
 * The one place that decides who may see and set salaries (ADR 0015, Decision 7, amendment f6ce8bba).
 * Confirmed by the user (2026-11-05): writes need read + create; `:read` alone only sees.
 */
export function useSalaryAccess(): { canSee: boolean; canSet: boolean } {
  const canRead = useCan("employee_payment:read");
  const canCreate = useCan("employee_payment:create");
  return { canSee: canRead, canSet: canRead && canCreate };
}
