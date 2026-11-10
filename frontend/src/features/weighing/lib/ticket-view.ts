import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { kgDecimalToGrams } from "@/lib/units";

import type { Ticket, TicketParticipant } from "../api/tickets";
import { IN_STOCK_STATUSES, type PartnerType } from "./labels";

export type RejectionFix = "sale" | "product" | "producer" | "correct" | null;

export type RejectionCause = {
  text: string;
  short: string | null;
  fix: RejectionFix;
  code: string | null;
};

const REJECTIONS: Readonly<Record<string, Omit<RejectionCause, "code">>> = {
  insufficient_stock: {
    text: "O produtor não tem essa quantidade no estoque. Se ele vai comprar a diferença, registre a venda para ele e relance o ticket.",
    short: "o produtor não tem essa quantidade no estoque.",
    fix: "sale",
  },
  product_not_found: {
    text: "O produto vinculado não existe mais no estoque. Vincule o código da balança a outro produto e relance o ticket.",
    short: "o produto vinculado não existe mais no estoque.",
    fix: "product",
  },
  product_unit_not_kilogram: {
    text: "O produto vinculado não é medido em quilos, e a balança pesa em quilos. Vincule o código a um produto em quilos e relance o ticket.",
    short: "o produto vinculado não é medido em quilos, e a balança pesa em quilos.",
    fix: "product",
  },
  owner_not_found: {
    text: "O produtor vinculado não existe mais no sistema. Vincule o código do produtor a outro parceiro e relance o ticket.",
    short: "o produtor vinculado não existe mais no sistema.",
    fix: "producer",
  },
  harvest_not_found: {
    text: "A safra escolhida para o ticket não existe mais. Relance o ticket e escolha outra safra.",
    short: "a safra escolhida para o ticket não existe mais.",
    fix: null,
  },
  invalid: {
    text: "O estoque não aceitou a quantidade deste ticket. Confira o peso líquido, corrija o ticket e relance.",
    short: "o estoque não aceitou a quantidade deste ticket.",
    fix: "correct",
  },
};

// insufficient_stock after ADR 0013 is only the company's own stock (D9 text) or a partner's non-grain product.
const OWN_STOCK_REFUSAL: Omit<RejectionCause, "code"> = {
  text: "O estoque da companhia não tem essa quantidade. Se o grão saiu mesmo, o ticket entra na sobra técnica no fechamento da safra.",
  short: "o estoque da companhia não tem essa quantidade.",
  fix: null,
};

const NON_GRAIN_REFUSAL: Omit<RejectionCause, "code"> = {
  text: "O produtor não tem essa quantidade deste produto no estoque, e só grão pode ficar com saldo negativo. Registre a entrada do produto para ele, ou a venda se ele comprou da empresa, e depois relance o ticket.",
  short: "o produtor não tem essa quantidade deste produto no estoque.",
  fix: null,
};

const UNKNOWN_REJECTION =
  "O estoque recusou este ticket. Tente relançar; se recusar de novo, avise quem cuida do sistema.";

const REVERSAL_REJECTIONS: Readonly<Record<string, string>> = {
  insufficient_stock:
    "O estoque já não tem a quantidade deste ticket. Por exemplo, o grão já foi vendido. Registre o que falta no estoque e tente de novo.",
  product_not_found: "O produto deste ticket não existe mais no estoque.",
  movement_not_found: "O estoque não achou o movimento deste ticket. Avise quem cuida do sistema.",
  invalid: "O estoque não conseguiu desfazer este lançamento. Avise quem cuida do sistema.",
};

const UNKNOWN_REVERSAL_REJECTION = "O estoque recusou desfazer o lançamento.";

export const REFUSED_BEFORE = "O estoque recusou este ticket antes";

export function rejectionCause(code: string, ticket?: Pick<Ticket, "product" | "participants">): RejectionCause {
  if (code === "insufficient_stock" && ticket) {
    if (participantOf(ticket, "producer")?.own_stock) return { ...OWN_STOCK_REFUSAL, code: null };
    if (ticket.product !== null && !isGrainTicket(ticket)) return { ...NON_GRAIN_REFUSAL, code: null };
  }
  const known = Object.hasOwn(REJECTIONS, code) ? REJECTIONS[code] : undefined;
  if (known) return { ...known, code: null };
  return { text: UNKNOWN_REJECTION, short: null, fix: null, code };
}

export function reversalRejection(code: string): { text: string; code: string | null } {
  const known = Object.hasOwn(REVERSAL_REJECTIONS, code) ? REVERSAL_REJECTIONS[code] : undefined;
  return known ? { text: known, code: null } : { text: UNKNOWN_REVERSAL_REJECTION, code };
}

export function refusedBeforeText(code: string, ticket?: Pick<Ticket, "product" | "participants">): string {
  const { short } = rejectionCause(code, ticket);
  return short ? `${REFUSED_BEFORE}: ${short}` : `${REFUSED_BEFORE}.`;
}

export function participantOf(ticket: Pick<Ticket, "participants">, role: PartnerType): TicketParticipant | null {
  return ticket.participants.find((participant) => participant.partner_type === role) ?? null;
}

export function isParticipantLinked(participant: Pick<TicketParticipant, "partner_id" | "own_stock">): boolean {
  return participant.partner_id !== null || participant.own_stock;
}

export type MissingLinks = {
  product: boolean;
  producer: "none" | "unlinked" | null;
};

export function missingLinks(ticket: Pick<Ticket, "product" | "participants">): MissingLinks {
  const producer = participantOf(ticket, "producer");
  return {
    product: ticket.product !== null && ticket.product.product_id === null,
    producer: producer === null ? "none" : isParticipantLinked(producer) ? null : "unlinked",
  };
}

export function linksComplete(ticket: Pick<Ticket, "product" | "participants">): boolean {
  const missing = missingLinks(ticket);
  return ticket.product !== null && !missing.product && missing.producer === null;
}

export function isGrainTicket(ticket: Pick<Ticket, "product">): boolean {
  return ticket.product?.product_category === GRAIN_CATEGORY;
}

export function decimalWithComma(value: string | null): string | null {
  return value === null ? null : value.replace(".", ",");
}

export function discountsTotal(ticket: Pick<Ticket, "discounts">): number {
  return ticket.discounts.reduce((sum, discount) => sum + (kgDecimalToGrams(discount.weight_kg) ?? 0), 0);
}

export const SENT_BEFORE_RULE = "Lançado pelo peso líquido (regra anterior).";

export function sentBeforeRule(
  ticket: Pick<Ticket, "stock_status" | "stock_weight_kg">,
): boolean {
  return (
    ticket.stock_weight_kg === null &&
    IN_STOCK_STATUSES.includes(ticket.stock_status)
  );
}

export function stockWeightOf(
  ticket: Pick<
    Ticket,
    "stock_status" | "stock_weight_kg" | "net_weight_kg" | "final_weight_kg"
  >,
): number | string {
  if (ticket.stock_weight_kg !== null) return ticket.stock_weight_kg;
  return sentBeforeRule(ticket) ? ticket.net_weight_kg : ticket.final_weight_kg;
}
