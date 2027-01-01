import { useCan } from "@/lib/account/active-company-context";

export function useCanUntieNote(): boolean {
  const canRead = useCan("invoice:read");
  const canUpdate = useCan("invoice:update");
  return canRead && canUpdate;
}
