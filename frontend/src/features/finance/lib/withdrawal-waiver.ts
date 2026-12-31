import type { Withdrawal } from "../api/withdrawals";
import { sacksText } from "./commercial";

export const WITHDRAWAL_WAIVER_TEXTS = {
  waivedTitle: "Isenta pelo contrato de serviço",
  seeContract: "Ver o contrato",
  waived: "Isenta",
  charged: "Cobrada",
  byContract: "por contrato de serviço",
  fullBadge: "Isenta pelo contrato",
  partialBadge: "Isenção parcial",
};

type WaiverFields = Pick<Withdrawal, "waived_quantity" | "charged_quantity" | "waiver_allocations">;

export function isWaived(withdrawal: Pick<Withdrawal, "waived_quantity">): boolean {
  return withdrawal.waived_quantity > 0;
}

export function isFullyWaived(withdrawal: Pick<Withdrawal, "waived_quantity" | "charged_quantity">): boolean {
  return withdrawal.waived_quantity > 0 && withdrawal.charged_quantity === 0;
}

export function sortedAllocations(withdrawal: Pick<Withdrawal, "waiver_allocations">) {
  return [...(withdrawal.waiver_allocations ?? [])].sort((a, b) => a.position - b.position);
}

function contractsText(withdrawal: WaiverFields): string {
  const numbers = sortedAllocations(withdrawal)
    .map((allocation) => allocation.number)
    .filter((number): number is string => number !== null);
  if (withdrawal.waiver_allocations === null || numbers.length === 0) return "de um contrato de serviço";
  return `do contrato de serviço ${numbers.join(", ")}`;
}

export function fullyWaivedSentence(withdrawal: WaiverFields): string {
  return `A taxa de secagem e limpeza não foi cobrada: as ${sacksText(withdrawal.waived_quantity)} saíram dentro do saldo de isenção ${contractsText(withdrawal)}.`;
}

export function partlyWaivedSentence(withdrawal: WaiverFields): string {
  return `${sacksText(withdrawal.waived_quantity)} saíram com isenção ${contractsText(withdrawal)}.`;
}

export function missingFeeOnCharged(withdrawal: WaiverFields): string {
  return `A taxa de secagem e limpeza por saca, sobre ${sacksText(withdrawal.charged_quantity)}.`;
}
