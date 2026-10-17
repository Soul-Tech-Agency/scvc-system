import { formatCount } from "@/lib/formatters";

export const PARTNERS_PATH = "/parceiros";
export const NEW_PARTNER_PATH = "/parceiros/novo";

export function partnerPath(id: string): string {
  return `${PARTNERS_PATH}/${id}`;
}

export function partnerPaymentAccountsPath(id: string): string {
  return `${partnerPath(id)}/contas-para-pagamento`;
}

export function newPaymentAccountPath(id: string): string {
  return `${partnerPaymentAccountsPath(id)}/nova`;
}

export function paymentAccountPath(id: string, accountId: string): string {
  return `${partnerPaymentAccountsPath(id)}/${accountId}`;
}

export function partnerWithholdingsPath(id: string): string {
  return `${partnerPath(id)}/impostos-retidos`;
}

export function partnerCountText(total: number): string {
  return `${formatCount(total)} ${total === 1 ? "parceiro" : "parceiros"}`;
}

export function partnersFoundText(total: number): string {
  return total === 1
    ? "1 parceiro encontrado"
    : `${formatCount(total)} parceiros encontrados`;
}
