import { formatDateTime, formatMoney } from "@/lib/formatters";
import { closedMonthText } from "@/lib/month";
import { harvestText } from "@/lib/records/harvests";

import { changeOf } from "../api/scale-changes";
import {
  isHeldAtScale,
  type DeletionReason,
  type ScaleRemoval,
  type ScaleRemovalStatus,
  type TicketLink,
} from "../api/scale-removals";
import type { Ticket } from "../api/tickets";
import { MONTH_CLOSED } from "./closed-month";
import { SALE_HAS_NOTE } from "./ticket-view";

export const REVIEW_PATH = "/balanca/revisao";
export const REMOVALS_HREF = `${REVIEW_PATH}?aba=exclusoes`;
export const SEE_REMOVALS = "Abrir Exclusões";

export const REMOVED_AT_SCALE = "Excluído na balança";
export const BACK_AT_SCALE = "Voltou na balança";
export const REASON_PENDING = "Motivo pendente";
export const KEPT_LABEL = "Mantido no sistema";
export const KEEP_FIRST = "Decida a exclusão na balança antes de alterar o ticket.";
export const DECIDE_FIRST = "Decida a exclusão acima antes de mexer no estoque.";
export const ASK_TO_DECIDE = "Peça a quem corrige tickets para decidir.";
export const OUT_OF_STOCK = "Este ticket já está fora do estoque. Para mantê-lo no estoque, é preciso lançar de novo.";
export const CAME_BACK = "Depois de excluído, o ticket voltou à balança.";
export const ACCEPT_LABEL = "Aceitar";
export const KEEP_LABEL = "Manter como está";
export const LINKS_NOT_READ = "Os lançamentos ligados a este ticket ainda não foram conferidos.";
export const CHANGE_PROCESSING =
  "O sistema ainda está processando esta alteração. Você poderá decidir quando ele terminar.";
export const LINKED_RECORDS = "Lançamentos ligados:";
export const BY_SYSTEM = "pelo sistema";
export const BY_EX_MEMBER = "por um ex-membro";

export const DELETION_REASONS: readonly { value: Exclude<DeletionReason, "redone">; label: string }[] = [
  { value: "duplicate", label: "Pesagem duplicada" },
  { value: "wrong_producer", label: "Produtor errado" },
  { value: "wrong_product", label: "Produto errado" },
  { value: "wrong_weight_redone", label: "Peso errado (refeito em outro ticket)" },
  { value: "truck_cancelled", label: "Caminhão desistiu ou cancelou" },
  { value: "test", label: "Teste" },
  { value: "other", label: "Outro" },
];

export function deletionReasonLabel(reason: DeletionReason): string {
  if (reason === "redone") return "Refeito em outro ticket";
  return DELETION_REASONS.find((option) => option.value === reason)?.label ?? reason;
}

export type ScaleBadgeLook = {
  label: string;
  short: string;
  detail: string | null;
  variant: "info" | "warning" | "outline" | "secondary";
  icon: "hourglass" | "alert" | "trash" | "pin";
};

const EXCLUDED_DETAIL: Readonly<Record<string, string>> = {
  reversed_by_system: "estoque estornado",
  not_in_stock: "sem estoque a estornar",
  already_reversed: "já estava desfeito no sistema",
  reversed_in_review: "estornado na revisão",
};

export function scaleBadgeLook(removal: Pick<ScaleRemoval, "status" | "outcome"> | null): ScaleBadgeLook | null {
  if (!removal) return null;
  const removed = (detail: string | null, variant: ScaleBadgeLook["variant"], icon: ScaleBadgeLook["icon"]) => ({
    label: detail ? `${REMOVED_AT_SCALE} · ${detail}` : REMOVED_AT_SCALE,
    short: REMOVED_AT_SCALE,
    detail,
    variant,
    icon,
  });
  switch (removal.status) {
    case "open":
      return removed("aguardando", "info", "hourglass");
    case "reverting":
      return removed("estornando", "info", "hourglass");
    case "in_review":
      return removed("para revisar", "warning", "alert");
    case "excluded":
      return removed(EXCLUDED_DETAIL[removal.outcome] ?? null, "outline", "trash");
    case "kept":
      return { label: KEPT_LABEL, short: KEPT_LABEL, detail: null, variant: "secondary", icon: "pin" };
    default:
      return null;
  }
}

export function isReasonPending(removal: Pick<ScaleRemoval, "status" | "reason"> | null): boolean {
  return removal !== null && removal.status !== "returned" && removal.reason === null;
}

export function isNotInStockForRevert(ticket: Pick<Ticket, "stock_status">): boolean {
  return !["posted", "requested", "reversal_requested"].includes(ticket.stock_status);
}

export function canDecide(status: ScaleRemovalStatus): { revert: boolean; keep: boolean } {
  return { revert: status === "in_review", keep: status === "in_review" || status === "excluded" };
}

export const CONSUMED_GUIDE =
  "Use “Manter como está” e depois “Desfazer lançamento” neste ticket: o sistema mostra o que vai acontecer antes de desfazer.";

const REASON_SENTENCES: Readonly<Record<string, string>> = {
  linked: "Tem lançamentos ligados:",
  backlog: "Exclusão antiga: espera a decisão de uma pessoa.",
  auto_off: "O sistema não estorna sozinho: uma pessoa precisa decidir.",
  daily_cap: "Limite diário de estornos automáticos atingido.",
  insufficient_stock: "Grão já consumido: vendido, comprado ou retirado.",
  linked_after_reversal: "Lançamento ligado depois do estorno. O estoque já foi estornado.",
  producer_change: "Troca de produtor.",
  product_change: "Troca de produto.",
  customer_change: "Troca de cliente.",
  direction_change: "Troca de sentido (entrada ou saída).",
  third_party_change: "O tipo da pesagem mudou (avulsa ↔ com produtor).",
  harvest_change: "Troca de safra.",
  date_other_harvest: "A nova data cai em outra safra.",
  harvest_unknown: "A safra do lançamento não está registrada.",
  month_closed: "Mês fechado no financeiro.",
  fee_charged: "Taxa de secagem e limpeza já cobrada.",
};

export function reviewReasonText(
  code: string,
  stockRejection: string | null,
  closedMonth: string | null = null,
): { text: string; known: boolean } {
  if (code === MONTH_CLOSED && closedMonth) return { text: closedMonthText(closedMonth), known: true };
  if (code === "stock_rejected" && stockRejection === "title_has_settlements") {
    return { text: "A conta da venda ou da retirada tem baixa. Estorne a baixa antes de estornar o ticket.", known: true };
  }
  if (code === "stock_rejected" && stockRejection === "sale_invoiced") return { text: SALE_HAS_NOTE, known: true };
  if (code === "stock_rejected") {
    return { text: `O estoque recusou o estorno: ${stockRejection ?? ""}.`, known: true };
  }
  const sentence = REASON_SENTENCES[code];
  return sentence ? { text: sentence, known: true } : { text: `Motivo: ${code}`, known: false };
}

export function linkChips(link: TicketLink): string[] {
  const detail = link.detail;
  switch (link.kind) {
    case "nfe":
      return [`NF-e ${detail?.number ?? link.reference ?? ""}`.trim()];
    case "sale": {
      const chips: string[] = [];
      if (detail?.contract_id) chips.push("Venda com contrato");
      if (detail?.fixation_ids && detail.fixation_ids.length > 0) chips.push("Venda com fixação");
      if (detail?.title_id) chips.push("Venda com título");
      return chips.length > 0 ? chips : ["Venda"];
    }
    case "withdrawal":
      return [detail?.title_id ? "Retirada com título da taxa" : "Retirada"];
    case "purchase":
      return ["Compra"];
    case "freight":
      return ["Frete"];
    case "service_contract":
      return [`Contrato de serviço ${link.reference ?? ""}`.trim()];
    case "harvest_closing":
      return [link.reference ? `Fechamento da ${harvestText(link.reference)}` : "Fechamento de safra"];
    case "title":
      return [`Título ${link.reference ?? ""}`.trim()];
    case "closed_harvest":
      return [link.reference ? `${harvestText(link.reference, "Safra")} fechada` : "Safra fechada"];
    default:
      return [link.reference ? `${link.kind} ${link.reference}` : link.kind];
  }
}

const LINK_ROUTES: Readonly<Record<string, { path: string; permission: string }>> = {
  nfe: { path: "/fiscal/notas", permission: "invoice:read" },
  sale: { path: "/comercial/vendas", permission: "sale:read" },
  withdrawal: { path: "/comercial/retiradas", permission: "withdrawal:read" },
  purchase: { path: "/comercial/compras", permission: "purchase:read" },
  freight: { path: "/financeiro/fretes", permission: "freight:read" },
  service_contract: { path: "/comercial/contratos/servico", permission: "service_contract:read" },
  harvest_closing: { path: "/comercial/fechamentos-de-safra", permission: "finance_report:read" },
};

export function linkTarget(link: TicketLink): { href: string; permission: string } | null {
  const route = LINK_ROUTES[link.kind];
  if (!route || !link.record_id) return null;
  return { href: `${route.path}/${link.record_id}`, permission: route.permission };
}

export function linkAmountText(link: TicketLink): string | null {
  const amount = link.detail?.title_amount_cents;
  if (amount === null || amount === undefined) return null;
  const settled = link.detail?.title_settled_cents;
  if (settled === null || settled === undefined) return formatMoney(amount);
  const deducted = link.detail?.title_advance_cents ?? 0;
  return [
    formatMoney(amount),
    ...(deducted > 0 ? [`abatido ${formatMoney(deducted)}`] : []),
    ...(deducted === 0 || settled > deducted ? [`baixado ${formatMoney(settled - deducted)}`] : []),
  ].join(", ");
}

export function advanceReturned(links: readonly TicketLink[]): number {
  const bills = new Map(
    links.flatMap(({ detail }) => (detail?.title_id ? [[detail.title_id, detail] as const] : [])),
  );
  let deducted = 0;
  let settled = 0;
  for (const bill of bills.values()) {
    deducted += bill.title_advance_cents ?? 0;
    settled += bill.title_settled_cents ?? 0;
  }
  return settled === deducted ? deducted : 0;
}

export function hasNfe(links: readonly TicketLink[]): TicketLink | null {
  return links.find((link) => link.kind === "nfe" && link.detail) ?? null;
}

const STAYING_NAMES: Readonly<Record<string, string>> = {
  freight: "o frete",
  service_contract: "o contrato de serviço",
  harvest_closing: "o fechamento da safra",
  closed_harvest: "a safra fechada",
  withdrawal: "o título da taxa",
  purchase: "a compra",
  title: "o título",
};

export function stayingText(links: readonly TicketLink[]): string | null {
  const nameOf = (link: TicketLink) =>
    link.kind === "withdrawal" && !link.detail?.title_id ? "a retirada" : STAYING_NAMES[link.kind];
  const names = [...new Set(links.map(nameOf).filter((name): name is string => !!name))];
  if (names.length === 0) return null;
  const list = names.length === 1 ? names.join("") : `${names.slice(0, -1).join(", ")} e ${names.at(-1) ?? ""}`;
  const sentence = names.length === 1
    ? `${list} continua; ajuste-o no registro de cada um.`
    : `${list} continuam; ajuste-os no registro de cada um.`;
  return sentence.charAt(0).toUpperCase() + sentence.slice(1);
}

export function isOutOfStock(
  ticket: Pick<Ticket, "stock_status">,
  episode: { reversed_at: string | null } | null,
): boolean {
  return Boolean(episode?.reversed_at) && ticket.stock_status === "reverted";
}

export function cameBack(removal: ScaleRemoval | null): boolean {
  if (removal?.status !== "in_review") return false;
  const presence = (removal.events ?? []).filter((event) => event.kind === "returned" || event.kind === "detected");
  return presence.at(-1)?.kind === "returned";
}

export function linksNotRead(episode: { status: string; links_checked_at: string | null } | null): boolean {
  return episode?.status === "in_review" && episode.links_checked_at === null;
}

export function keepLabel(removal: Pick<ScaleRemoval, "status">): string {
  return removal.status === "excluded" ? "Manter no sistema" : KEEP_LABEL;
}

export function changeWaitsFor(ticket: Ticket): string | null {
  if (changeOf(ticket)?.status !== "open") return null;
  if (ticket.stock_status === "requested" || ticket.stock_status === "reversal_requested") {
    return "O estoque ainda não respondeu sobre este ticket.";
  }
  if (ticket.scale_removal?.status === "excluded") {
    return "O ticket está excluído na balança. Para decidir a alteração, é preciso mantê-lo no sistema.";
  }
  if (isHeldAtScale(ticket)) return "A exclusão deste ticket na balança precisa ser decidida primeiro.";
  return null;
}

export function showsLinkedReason(reasons: readonly string[]): boolean {
  return reasons.includes("linked") || reasons.includes("linked_after_reversal");
}

export function removedLine(removal: ScaleRemoval): string {
  if (removal.removed_at_scale_at === null) return `Detectado em ${formatDateTime(removal.detected_at)}`;
  const who = removal.removed_by_scale_user ? ` por ${removal.removed_by_scale_user}` : "";
  return `Excluído na balança em ${formatDateTime(removal.removed_at_scale_at)}${who} · detectado em ${formatDateTime(removal.detected_at)}`;
}

export function originText(removal: Pick<ScaleRemoval, "origin">): string {
  return removal.origin === "reconciliation" ? "Conferência com a balança" : "Aplicativo da balança";
}

export function removedAt(removal: ScaleRemoval): string {
  return formatDateTime(removal.removed_at_scale_at ?? removal.detected_at);
}

export function reasonAuthor(removal: ScaleRemoval): string | null {
  const by = removal.reason_set_by;
  if (!by || !removal.reason_set_at) return null;
  const at = formatDateTime(removal.reason_set_at);
  if (by.kind === "system") return `${BY_SYSTEM}, ${at}`;
  return by.name === null ? `${BY_EX_MEMBER}, ${at}` : `por ${by.name}, ${at}`;
}

export function exclusionsLeftText(count: number): string {
  if (count === 0) return "";
  return count === 1 ? "Resta 1 exclusão para revisar." : `Restam ${count} exclusões para revisar.`;
}
