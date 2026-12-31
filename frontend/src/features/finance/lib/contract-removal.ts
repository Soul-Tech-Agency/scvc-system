import { formatDate } from "@/lib/formatters";

import type { Contract } from "../api/contracts";
import { kindOfContract } from "./contracts";

export const REMOVED_CONTRACT_TEXTS = {
  badge: "Removido",
  noReason: "Sem motivo registrado",
  unknownMember: "Usuário removido",
  restore: "Trazer de volta",
};

export type RemovalStep = "settlements" | "reopen" | "loads" | "fixations" | "advance";

export function contractRemovalSteps(
  contract: Pick<Contract, "kind" | "status" | "delivered" | "fixed" | "shortfall" | "advance_balance" | "advances">,
): RemovalStep[] {
  const tied: RemovalStep[] = [];
  if (contract.delivered > 0) tied.push("loads");
  if (kindOfContract(contract.kind) === "sale" && contract.fixed > 0) tied.push("fixations");
  if ((contract.advance_balance ?? 0) > 0 || (contract.advances?.items ?? []).some((advance) => !advance.reversal)) {
    tied.push("advance");
  }
  if (contract.shortfall || (contract.status === "closed" && tied.length > 0)) tied.unshift("reopen");
  return tied.length > 0 ? ["settlements", ...tied] : [];
}

export function removedWhen({ deleted_at, removed_by_name }: Pick<Contract, "deleted_at" | "removed_by_name">): string {
  return `${removed_by_name ? `por ${removed_by_name} ` : ""}em ${formatDate(deleted_at)}`;
}

export function removalReason({ removal_reason }: Pick<Contract, "removal_reason">): string {
  return removal_reason || REMOVED_CONTRACT_TEXTS.noReason;
}
