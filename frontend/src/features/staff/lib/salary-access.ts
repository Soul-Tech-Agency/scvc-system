import { useCan } from "@/lib/account/active-company-context";

/**
 * The one place that decides who may see and set salaries (ADR 0015, Decision 7, amendment f6ce8bba).
 * User confirmation pending on `:create`: if `employee_payment:read` alone is enough to write, drop `canCreate` here.
 */
export function useSalaryAccess(): { canSee: boolean; canSet: boolean } {
  const canRead = useCan("employee_payment:read");
  const canCreate = useCan("employee_payment:create");
  return { canSee: canRead, canSet: canRead && canCreate };
}
