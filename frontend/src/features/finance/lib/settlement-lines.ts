import { REFUND_SETTLEMENT } from "../shared-accounts/intercompany";
import { CREDIT_USE } from "./customer-credit-texts";

export function movesNoMoney(purpose: string | null): boolean {
  return purpose === REFUND_SETTLEMENT || purpose === "encontro" || purpose === CREDIT_USE;
}
