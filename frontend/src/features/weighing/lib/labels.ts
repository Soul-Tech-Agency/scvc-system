import { formatCount } from "@/lib/formatters";
import { PARTNER_TYPE_LABELS, type PartnerType } from "@/lib/records/partners";

import type { Direction, StockStatus } from "../api/tickets";

export { PARTNER_TYPE_LABELS };
export type { PartnerType };

export const TICKETS_PATH = "/balanca/tickets";
export const SCALES_PATH = "/balanca/balancas";
export const NEW_SCALE_PATH = "/balanca/balancas/nova";
export const PARTICIPANT_CODES_PATH = "/balanca/codigos/participantes";
export const PRODUCT_CODES_PATH = "/balanca/codigos/produtos";
export const DISCOUNT_CODES_PATH = "/balanca/codigos/descontos";

export const STOCK_STATUSES: readonly StockStatus[] = [
  "skipped",
  "awaiting_links",
  "requested",
  "posted",
  "rejected",
  "reversal_requested",
  "reverted",
];

export const STOCK_STATUS_LABELS: Readonly<Record<StockStatus, string>> = {
  skipped: "Fora do estoque",
  awaiting_links: "Aguardando vínculo",
  requested: "Aguardando o estoque",
  posted: "No estoque",
  rejected: "Recusado pelo estoque",
  reversal_requested: "Desfazendo no estoque",
  reverted: "Lançamento desfeito",
};

export const DIRECTIONS: readonly Direction[] = ["inbound", "outbound"];

export const DIRECTION_LABELS: Readonly<Record<Direction, string>> = {
  inbound: "Entrada",
  outbound: "Saída",
};

export const ROLE_FILTER_ORDER: readonly PartnerType[] = [
  "producer",
  "customer",
  "carrier",
  "grain_merchant",
  "driver",
];

export const TICKET_ROLE_ORDER: readonly PartnerType[] = [
  "producer",
  "customer",
  "carrier",
  "driver",
  "grain_merchant",
];

export const IN_STOCK_STATUSES: readonly StockStatus[] = ["requested", "posted", "reversal_requested"];
export const WAITING_STATUSES: readonly StockStatus[] = ["requested", "reversal_requested"];
export const REPOSTABLE_STATUSES: readonly StockStatus[] = ["rejected", "reverted"];

export const UNDO_FIRST = "Desfaça o lançamento antes.";
export const EX_MEMBER = "Ex-membro";
export const NO_CODES_PERMISSION = "Você não tem permissão para ver os códigos da balança.";
export const OWN_STOCK_LABEL = "Estoque da companhia";
export const REMOVED_PARTNER = "Parceiro removido";
export const REMOVED_PRODUCT = "Produto removido";
export const NOT_LINKED = "Sem vínculo";
export const NETWORK_TEXT = "Sem conexão com o servidor. Confira a internet e tente de novo.";
export const REFRESH_LABEL = "Atualizar";

export function isInStock(status: StockStatus): boolean {
  return IN_STOCK_STATUSES.includes(status);
}

export function isWaiting(status: StockStatus): boolean {
  return WAITING_STATUSES.includes(status);
}

export function isRepostable(status: StockStatus): boolean {
  return REPOSTABLE_STATUSES.includes(status);
}

function plural(count: number, one: string, many: string): string {
  return count === 1 ? `1 ${one}` : `${formatCount(count)} ${many}`;
}

export function scaleCountText(total: number): string {
  return plural(total, "balança", "balanças");
}

export function ticketCountText(total: number): string {
  return plural(total, "ticket", "tickets");
}

export function ticketsFoundText(total: number): string {
  return plural(total, "ticket encontrado", "tickets encontrados");
}

export function codeCountText(total: number, unlinkedView: boolean): string {
  return unlinkedView
    ? plural(total, "código sem vínculo", "códigos sem vínculo")
    : plural(total, "código", "códigos");
}

export function codesFoundText(total: number): string {
  return plural(total, "código encontrado", "códigos encontrados");
}

export function discountCountText(total: number): string {
  return plural(total, "desconto", "descontos");
}

export function discountsFoundText(total: number): string {
  return plural(total, "desconto encontrado", "descontos encontrados");
}

export function codeOptionCountText(count: number): string {
  return plural(count, "código", "códigos");
}

export function awaitingLinksLine(count: number): string {
  return count === 1
    ? "1 ticket aguarda vínculo e ainda não entrou no estoque."
    : `${formatCount(count)} tickets aguardam vínculo e ainda não entraram no estoque.`;
}

export function rejectedLine(count: number): string {
  return count === 1
    ? "1 ticket foi recusado pelo estoque."
    : `${formatCount(count)} tickets foram recusados pelo estoque.`;
}

export function codeName(name: string | null, code: string | null): string {
  return name ?? `Código ${code ?? ""}`.trim();
}

export function codeSuffix(code: string | null): string {
  return code ? `código ${code}` : "";
}

export function auditHref(entity: string, id: string): string {
  return `/auditoria/alteracoes?entidade=${entity}&registro=${id}`;
}

export function ticketHref(id: string): string {
  return `${TICKETS_PATH}/${id}`;
}

export function correctionHref(id: string): string {
  return `${TICKETS_PATH}/${id}/corrigir`;
}

export function scaleHref(id: string): string {
  return `${SCALES_PATH}/${id}`;
}

export const REMOVED_AT_SCALE_LABEL = "Excluído na balança";
