import { useCan } from "@/lib/account/active-company-context";

export function useHidesPay(): boolean {
  const readsBills = useCan("title_without_salary:read");
  const readsPay = useCan("salary:read");
  return readsBills && !readsPay;
}
