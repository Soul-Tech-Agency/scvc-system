import { formatCount } from "@/lib/formatters";

export const PARTNERS_PATH = "/parceiros";
export const NEW_PARTNER_PATH = "/parceiros/novo";

export function partnerPath(id: string): string {
  return `${PARTNERS_PATH}/${id}`;
}

export function partnerCountText(total: number): string {
  return `${formatCount(total)} ${total === 1 ? "parceiro" : "parceiros"}`;
}

export function partnersFoundText(total: number): string {
  return total === 1
    ? "1 parceiro encontrado"
    : `${formatCount(total)} parceiros encontrados`;
}
