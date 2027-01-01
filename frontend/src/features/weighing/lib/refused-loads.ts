import { WITHOUT_HARVEST_LABEL } from "@/components/shared/harvest-select";
import { formatCount } from "@/lib/formatters";
import { closedMonthText } from "@/lib/month";
import { harvestText } from "@/lib/records/harvests";

import type { RefusedLoad } from "../api/refused-tickets";
import type { Ticket } from "../api/tickets";
import { heldByOldTicketText, waitingText, waitsForMonth } from "./closed-month";
import { duplicateLines } from "./do-not-post";
import {
  ASK_FOR_ENTRY,
  OWN_STOCK_LABEL,
  POSSIBLE_DUPLICATE,
  REMOVED_PARTNER,
  REMOVED_PRODUCT,
  SITUATION_LABELS,
  codeName,
  situationOf,
  ticketHref,
} from "./labels";
import { REMOVALS_HREF, SEE_REMOVALS } from "./scale-removal";
import { NOTE_HAS_PURCHASE, participantOf, rejectionCause } from "./ticket-view";

export const REPOST_MANY_ACTIVE: boolean = true;

const NO_BALANCE = "insufficient_stock";
const UNKNOWN_BLOCKER = "Não dá para relançar agora. Abra o ticket para ver o motivo.";
const UNTIE_NOTE = "Desligue a nota do ticket (na página da nota, “Mais ações” e “Desligar do ticket”).";
const ASK_TO_UNTIE = "Peça a quem pode editar notas para desligar a nota do ticket.";
const REPOST_ON_ITS_PAGE = "Com a nota desligada, relance o ticket na página dele.";
const SAME_AS_THE_CAUSE: readonly string[] = ["product_not_found", "product_unit_not_kilogram", "owner_not_found"];
const BLOCKERS: Readonly<Record<string, string>> = {
  awaiting_links: "Confira o produto e o produtor, vincule ou corrija, e relance.",
  ticket_not_for_stock: "Este ticket não vai ao estoque como está: confira o produto e o peso.",
  application_required:
    "Defensivo e fertilizante da fazenda só saem por uma aplicação no talhão, ou com o comprador vinculado no ticket.",
  ticket_removed_at_scale: "Excluído na balança. Decida a exclusão antes de relançar.",
  harvest_not_found: "A safra escolhida não existe mais ou é de outra cultura. Abra o ticket e relance com outra safra.",
};

type LoadLink = { href: string; label: string };

export type LoadView = { canRepost: boolean; text: string | null; link: LoadLink | null };

export function ticketLink({ id, scale_code }: Pick<Ticket, "id" | "scale_code">): LoadLink {
  return { href: ticketHref(id), label: `Abrir ticket ${scale_code}` };
}

function noBalanceText(canRegister: boolean): string {
  const next = canRegister
    ? "Registre no estoque a entrada que faltou e depois relance"
    : `${ASK_FOR_ENTRY}; depois relance`;
  return `Hoje o estoque recusaria de novo: falta saldo. ${next}.`;
}

function blockerText(code: string | null, ticket: Ticket, canRegister: boolean): string {
  if (code === NO_BALANCE) return noBalanceText(canRegister);
  if (code === POSSIBLE_DUPLICATE) {
    return duplicateLines(ticket).map((line) => line.text).join(" ") || rejectionCause(code).text;
  }
  if (code && SAME_AS_THE_CAUSE.includes(code)) return rejectionCause(code, ticket).text;
  return code && Object.hasOwn(BLOCKERS, code) ? BLOCKERS[code] : UNKNOWN_BLOCKER;
}

export function waitsForStockText({ scale_code }: Pick<Ticket, "scale_code">): string {
  return `Esperando a resposta do estoque sobre o ticket ${scale_code}.`;
}

export function lacksBalance({ repost_blocker }: Pick<RefusedLoad, "repost_blocker">): boolean {
  return repost_blocker === NO_BALANCE;
}

export function loadView(
  load: RefusedLoad,
  waiting: readonly Ticket[] = [],
  canRegister = true,
  canUntieNote = true,
): LoadView {
  const { ticket } = load;
  const { closed_month: month, old_ticket_in_review: old } = ticket;
  if (old) {
    return {
      canRepost: false,
      text: heldByOldTicketText(old.scale_code, month),
      link: { href: REMOVALS_HREF, label: SEE_REMOVALS },
    };
  }
  if (!load.can_repost && !(month && lacksBalance(load))) {
    return { canRepost: false, text: blockerText(load.repost_blocker, ticket, canRegister), link: ticketLink(ticket) };
  }
  if (ticket.stock_rejection === NOTE_HAS_PURCHASE) {
    return {
      canRepost: false,
      text: `${canUntieNote ? UNTIE_NOTE : ASK_TO_UNTIE} ${REPOST_ON_ITS_PAGE}`,
      link: ticketLink(ticket),
    };
  }
  if (month && waitsForMonth(ticket)) return { canRepost: false, text: waitingText(month), link: null };
  const sent = waiting.find(({ product }) => product?.product_id === ticket.product?.product_id);
  if (sent) return { canRepost: false, text: waitsForStockText(sent), link: null };
  return { canRepost: true, text: month ? closedMonthText(month) : null, link: null };
}

function nameOf(linked: string | null, sent: string | null, code: string | null, removed: string): string {
  return linked ?? sent ?? (code ? codeName(null, code) : removed);
}

export function productText({ product }: Pick<Ticket, "product">): string {
  return product ? nameOf(product.product_name, product.name, product.external_id, REMOVED_PRODUCT) : "Sem produto";
}

export function ownerText(ticket: Pick<Ticket, "participants">): string {
  const producer = participantOf(ticket, "producer");
  if (!producer) return "Sem produtor";
  if (producer.own_stock) return OWN_STOCK_LABEL;
  return nameOf(producer.partner_name, producer.name, producer.external_id, REMOVED_PARTNER);
}

export function refusedText(ticket: Ticket): string {
  const { short, code } = rejectionCause(ticket.stock_rejection ?? "", ticket);
  if (short) return `Quando foi recusada: ${short}`;
  return code ? `O estoque recusou esta carga (código ${code}).` : "O estoque recusou esta carga.";
}

export function harvestLabel({ harvest_id, harvest_name }: { harvest_id: string | null; harvest_name: string | null }): string {
  if (harvest_id === null) return WITHOUT_HARVEST_LABEL;
  return harvest_name === null ? "Safra não encontrada" : harvestText(harvest_name, "Safra");
}

export function harvestNames({ balance_harvests }: Pick<RefusedLoad, "balance_harvests">): string[] {
  return (balance_harvests ?? []).map(harvestLabel);
}

function sameGrain(one: Ticket, other: Ticket): boolean {
  const owner = participantOf(one, "producer");
  const otherOwner = participantOf(other, "producer");
  return (
    one.product?.product_id === other.product?.product_id &&
    owner?.own_stock === otherOwner?.own_stock &&
    owner?.partner_id === otherOwner?.partner_id
  );
}

export function hasOlderLoad(load: RefusedLoad, newestFirst: readonly RefusedLoad[]): boolean {
  const at = newestFirst.findIndex(({ ticket }) => ticket.id === load.ticket.id);
  if (at < 0) return false;
  return newestFirst
    .slice(at + 1)
    .some((other) => sameGrain(other.ticket, load.ticket) && loadView(other).canRepost);
}

export function loadCountText(total: number): string {
  return total === 1
    ? "1 carga que ainda não entrou no estoque"
    : `${formatCount(total)} cargas que ainda não entraram no estoque`;
}

export type StockAnswer = { tone: "success" | "info" | "error"; text: string };

export function answerOf(code: string, ticket: Ticket | null): StockAnswer {
  if (!ticket) {
    return { tone: "info", text: `Ticket ${code} ainda sem resposta do estoque. Confira daqui a pouco.` };
  }
  if (ticket.stock_status === "posted") return { tone: "success", text: `Ticket ${code} foi lançado no estoque.` };
  if (waitsForMonth(ticket)) return { tone: "info", text: `Ticket ${code} espera o mês reabrir e entra sozinho.` };
  const situation = situationOf(ticket);
  if (situation !== "rejected") return { tone: "info", text: `Ticket ${code}: ${SITUATION_LABELS[situation]}.` };
  const { short } = rejectionCause(ticket.stock_rejection ?? "", ticket);
  return {
    tone: "error",
    text: `Ticket ${code} foi recusado de novo${short ? `: ${short}` : ". Abra o ticket para ver o motivo."}`,
  };
}
