import { CONTRACT_ADVANCES_OFFERED } from "./contract-advances";
import { useCanAll } from "./use-can-all";

export function useCanDeductAdvance(): boolean {
  const allowed = useCanAll("settlement:create", "contract:read", "title:read");
  return CONTRACT_ADVANCES_OFFERED && allowed;
}
