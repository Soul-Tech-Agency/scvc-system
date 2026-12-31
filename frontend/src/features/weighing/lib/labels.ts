import { formatCount } from "@/lib/formatters";
import { PARTNER_TYPE_LABELS, type PartnerType } from "@/lib/records/partners";
import { PARTICIPANT_CODES_PATH, PRODUCT_CODES_PATH, TICKETS_PATH } from "@/lib/routes";

import type { ManualReason, TicketOrigin } from "./manual-ticket";
import type { ReceivedTickets } from "../api/aliases";
import type { Direction, StockStatus, Ticket, TicketListParams } from "../api/tickets";

export { PARTNER_TYPE_LABELS };
export type { PartnerType };
export { PARTICIPANT_CODES_PATH, PRODUCT_CODES_PATH, TICKETS_PATH };

export const NEW_MANUAL_TICKET_PATH = "/balanca/tickets/novo";
export const SCALES_PATH = "/balanca/balancas";
export const NEW_SCALE_PATH = "/balanca/balancas/nova";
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

export type Situation =
  | StockStatus
  | "conferir_duplicado"
  | "nao_lancado"
  | "esperando_aprovacao"
  | "aprovacao_recusada";
export type SituationTicket = Pick<Ticket, "stock_status" | "stock_rejection" | "do_not_post">;

export const SITUATIONS: readonly Situation[] = [
  ...STOCK_STATUSES,
  "conferir_duplicado",
  "nao_lancado",
  "esperando_aprovacao",
  "aprovacao_recusada",
];

export const SITUATION_LABELS: Readonly<Record<Situation, string>> = {
  ...STOCK_STATUS_LABELS,
  conferir_duplicado: "Conferir duplicado",
  nao_lancado: "Não lançado",
  esperando_aprovacao: "Esperando aprovação",
  aprovacao_recusada: "Recusado na aprovação",
};

export const SITUATION_PARAMS: Readonly<Record<Situation, TicketListParams>> = {
  skipped: { stock_status: "skipped", do_not_post: false },
  awaiting_links: { stock_status: "awaiting_links" },
  requested: { stock_status: "requested" },
  posted: { stock_status: "posted" },
  rejected: { stock_status: "rejected", possible_duplicate: false, awaiting_month: false, manual_approval: "none" },
  reversal_requested: { stock_status: "reversal_requested" },
  reverted: { stock_status: "reverted" },
  conferir_duplicado: { possible_duplicate: true },
  nao_lancado: { do_not_post: true },
  esperando_aprovacao: { manual_approval: "waiting" },
  aprovacao_recusada: { manual_approval: "refused" },
};

export const POSSIBLE_DUPLICATE = "possible_duplicate";
export const AWAITING_APPROVAL = "awaiting_approval";
export const APPROVAL_REFUSED = "approval_refused";

const REJECTED_SITUATIONS: ReadonlyMap<string | null, Situation> = new Map<string | null, Situation>([
  [POSSIBLE_DUPLICATE, "conferir_duplicado"],
  [AWAITING_APPROVAL, "esperando_aprovacao"],
  [APPROVAL_REFUSED, "aprovacao_recusada"],
]);

export function situationOf(ticket: SituationTicket): Situation {
  if (ticket.do_not_post) return "nao_lancado";
  if (ticket.stock_status !== "rejected") return ticket.stock_status;
  return REJECTED_SITUATIONS.get(ticket.stock_rejection) ?? "rejected";
}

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

export const ORIGINS: readonly TicketOrigin[] = ["scale", "manual"];

export const ORIGIN_LABELS: Readonly<Record<TicketOrigin, string>> = {
  scale: "Balança",
  manual: "Manual",
};

export const MANUAL_REASON_LABELS: Readonly<Record<ManualReason, string>> = {
  scale_down: "Balança fora do ar",
  other_scale: "Pesado em outra balança",
  paper_ticket: "Ticket antigo em papel",
  other: "Outro",
};

export const REASON_NOT_GIVEN = "Não informado";

export const MANUAL_PERMISSION = "manual_ticket:create";
export const NEW_MANUAL_TICKET_LABEL = "Novo ticket manual";
export const MANUAL_MARK = "Manual";
export const MANUAL_MARK_TITLE = "Ticket lançado manualmente, sem balança.";

export function manualReasonText(reason: ManualReason, text: string | null): string {
  if (reason !== "other" || !text) return MANUAL_REASON_LABELS[reason];
  return text === REASON_NOT_GIVEN ? REASON_NOT_GIVEN : `Outro: ${text}`;
}

export const IN_STOCK_STATUSES: readonly StockStatus[] = ["requested", "posted", "reversal_requested"];
export const WAITING_STATUSES: readonly StockStatus[] = ["requested", "reversal_requested"];
export const REPOSTABLE_SITUATIONS: readonly Situation[] = ["rejected", "reverted"];

export const UNDO_FIRST = "Desfaça o lançamento antes.";
export const EX_MEMBER = "Ex-membro";
export const NO_CODES_PERMISSION = "Você não tem permissão para ver os códigos da balança.";
export const OWN_STOCK_LABEL = "Estoque da companhia";
export const REMOVED_PARTNER = "Parceiro removido";
export const REMOVED_PRODUCT = "Produto removido";
export const NOT_LINKED = "Sem vínculo";
export const NETWORK_TEXT = "Sem conexão com o servidor. Confira a internet e tente de novo.";
export const REFRESH_LABEL = "Atualizar";
export const ASK_FOR_ENTRY = "Peça a quem lança no estoque a entrada que faltou";

export function missingStockText(canRegister: boolean): string {
  return canRegister ? "Registre o que falta no estoque e tente de novo." : `${ASK_FOR_ENTRY}; depois tente de novo.`;
}

export function isInStock(status: StockStatus): boolean {
  return IN_STOCK_STATUSES.includes(status);
}

export function isWaiting(status: StockStatus): boolean {
  return WAITING_STATUSES.includes(status);
}

export function isRepostable(ticket: SituationTicket): boolean {
  return REPOSTABLE_SITUATIONS.includes(situationOf(ticket));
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

function twoMoisturesText(tickets: number, twice: number): string {
  if (twice === 0) return "";
  if (tickets === 1) return " Ele fica com duas umidades e deixa de ser cobrado.";
  if (twice === 1) return " 1 deles fica com duas umidades e deixa de ser cobrado.";
  return ` ${formatCount(twice)} deles ficam com duas umidades e deixam de ser cobrados.`;
}

export function receivedTicketsText({ tickets, with_two_moistures }: ReceivedTickets): string {
  if (tickets === 0) return "Não há mais ticket já lançado para mudar.";
  const changed = plural(tickets, "ticket já lançado", "tickets já lançados");
  return `Isto muda a secagem e a taxa de ${changed}.${twoMoisturesText(tickets, with_two_moistures)} Medição já emitida não muda.`;
}

export function codeOptionCountText(count: number): string {
  return plural(count, "código", "códigos");
}

export function possibleDuplicateLine(count: number): string {
  return count === 1
    ? "1 ticket pode ser duplicado. Confira antes de lançar."
    : `${formatCount(count)} tickets podem ser duplicados. Confira antes de lançar.`;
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
