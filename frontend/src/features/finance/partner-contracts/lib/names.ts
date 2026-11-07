import { formatQuantity } from "@/lib/units";

import type { PartnerContract, PartnerContractListItem } from "../api/types";

export const PARTNER_CONTRACTS_PATH = "/comercial/contratos-de-socios";
export const NEW_PARTNER_CONTRACT_PATH = `${PARTNER_CONTRACTS_PATH}/novo`;
export const SHAREHOLDER_SETTINGS_PATH = "/financeiro/configuracoes#socios";
export const PARTNER_CONTRACT_LABEL = "Contrato de sócio";
export const REMOVED_SELLER_LABEL = "Sócio removido";
export const REMOVED_BUYER_LABEL = "Comprador removido";

type Named = Pick<PartnerContractListItem, "number" | "seller_name" | "buyer_name">;

export function partnerContractPath(id: string): string {
  return `${PARTNER_CONTRACTS_PATH}/${id}`;
}

export function partnerContractEditPath(id: string): string {
  return `${PARTNER_CONTRACTS_PATH}/${id}/editar`;
}

export function newPartnerContractPath(prefill: { socio?: string; produto?: string; safra?: string } = {}): string {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(prefill)) if (value) query.set(key, value);
  const text = query.toString();
  return text ? `${NEW_PARTNER_CONTRACT_PATH}?${text}` : NEW_PARTNER_CONTRACT_PATH;
}

export function sellerOf(contract: Pick<Named, "seller_name">): string {
  return contract.seller_name ?? REMOVED_SELLER_LABEL;
}

export function buyerOf(contract: Pick<Named, "buyer_name">): string {
  return contract.buyer_name ?? REMOVED_BUYER_LABEL;
}

/** "Marco para Trading Y" */
export function partiesText(contract: Named): string {
  return `${sellerOf(contract)} para ${buyerOf(contract)}`;
}

/** "Contrato de sócio 004/2026 · Marco para Trading Y" */
export function fullName(contract: Named): string {
  return `${PARTNER_CONTRACT_LABEL} ${contract.number} · ${partiesText(contract)}`;
}

/** "o contrato de sócio 004/2026, de Marco para Trading Y" */
export function inSentence(contract: Named): string {
  return `o contrato de sócio ${contract.number}, de ${partiesText(contract)}`;
}

export function productLine(contract: Pick<PartnerContract, "product_name" | "harvest_name">): string {
  return [contract.product_name, contract.harvest_name].filter(Boolean).join(" · ");
}

export function sacks(grams: number): string {
  return formatQuantity(grams, "sc");
}

export function kilos(grams: number): string {
  return formatQuantity(grams, "kg");
}

export function countText(total: number): string {
  if (total === 0) return "Nenhum contrato";
  return total === 1 ? "1 contrato" : `${total} contratos`;
}

export function overDeliveredText(grams: number): string {
  return `Entregue acima do contrato: ${sacks(grams)}.`;
}
