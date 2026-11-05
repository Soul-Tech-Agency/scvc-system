import { useCan } from "@/lib/account/active-company-context";

export function useSalaryAccess(): { canSee: boolean; canSet: boolean } {
  const canRead = useCan("employee_payment:read");
  const canCreate = useCan("employee_payment:create");
  return { canSee: canRead, canSet: canRead && canCreate };
}
