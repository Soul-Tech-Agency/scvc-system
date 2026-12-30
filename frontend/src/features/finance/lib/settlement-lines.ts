import type { components } from "@/lib/api/schema";

import { REFUND_SETTLEMENT } from "../shared-accounts/intercompany";
import { isBalanceUse } from "./customer-credit-texts";

export const TITLE_REVERSAL = "reversal";

export const REVERSAL_LABEL = "Estorno da conta";

export function movesNoMoney(purpose: string | null): boolean {
  return purpose === TITLE_REVERSAL || purpose === REFUND_SETTLEMENT || purpose === "encontro" || isBalanceUse(purpose);
}

export function reversalText({ reason, by_name }: components["schemas"]["TitleReversalData"]): string {
  return by_name ? `${reason}, por ${by_name}` : reason;
}
