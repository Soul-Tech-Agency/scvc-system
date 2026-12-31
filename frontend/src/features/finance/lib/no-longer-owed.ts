import { formatMoney } from "@/lib/formatters";

export type UndoneBill = { no_longer_owed_amount?: number | null };

export function takesNothingMore(bill: UndoneBill): boolean {
  return bill.no_longer_owed_amount != null;
}

export function noLongerOwedText(amount: number): string {
  return `${formatMoney(amount)} não são mais devidos. Estorne as baixas para fechar a conta.`;
}
