import { useActiveCompany } from "@/lib/account/active-company-context";
import { hasPermission } from "@/lib/permissions";

export function useCanAll(...permissions: string[]): boolean {
  const membership = useActiveCompany()?.membership;
  return permissions.every((permission) => hasPermission(membership, permission));
}
