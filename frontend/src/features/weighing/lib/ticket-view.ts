import { closedMonthText } from "@/lib/month";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { kgDecimalToGrams } from "@/lib/units";

import { MONTH_REOPENED, PERIOD_CLOSED } from "./closed-month";
import { isManualTicket } from "./manual-ticket";
import type { Ticket, TicketParticipant } from "../api/tickets";
import { IN_STOCK_STATUSES, missingStockText, type PartnerType } from "./labels";

export type RejectionFix = "product" | "producer" | "correct" | "manual" | "note" | null;

export const NOTE_HAS_PURCHASE = "ticket_note_has_purchase";

export type RejectionCause = {
  text: string;
  short: string | null;
  fix: RejectionFix;
  code: string | null;
};

const REJECTIONS: Readonly<Record<string, Omit<RejectionCause, "code">>> = {
  insufficient_stock: {
    text: "O estoque recusou este ticket pela regra antiga, quando o saldo do parceiro não podia ficar negativo. Relance o ticket: ele entra no estoque e, se faltar saldo, o saldo fica negativo com um aviso em Estoque.",
    short: "o saldo do parceiro não podia ficar negativo (regra antiga).",
    fix: null,
  },
  product_not_found: {
    text: "O produto vinculado não existe mais no estoque. Vincule o código da balança a outro produto e relance o ticket.",
    short: "o produto vinculado não existia mais no estoque.",
    fix: "product",
  },
  product_unit_not_kilogram: {
    text: "O produto vinculado não é medido em quilos, e a balança pesa em quilos. Vincule o código a um produto em quilos e relance o ticket.",
    short: "o produto vinculado não era medido em quilos, e a balança pesa em quilos.",
    fix: "product",
  },
  owner_not_found: {
    text: "O produtor vinculado não existe mais no sistema. Vincule o código do produtor a outro parceiro e relance o ticket.",
    short: "o produtor vinculado não existia mais no sistema.",
    fix: "producer",
  },
  harvest_not_found: {
    text: "A safra escolhida para o ticket não existe mais. Relance o ticket e escolha outra safra.",
    short: "a safra escolhida para o ticket não existia mais.",
    fix: null,
  },
  period_closed: {
    text: MONTH_REOPENED,
    short: "o mês estava fechado no financeiro.",
    fix: null,
  },
  invalid: {
    text: "O estoque não aceitou a quantidade deste ticket. Confira o peso líquido, corrija o ticket e relance.",
    short: "o estoque não aceitou a quantidade deste ticket.",
    fix: "correct",
  },
  application_required: {
    text: "Defensivo e fertilizante da companhia só saem por aplicação no talhão. Registre a aplicação na lavoura. Se for venda ou devolução ao fornecedor, o ticket precisa ter o comprador.",
    short: "defensivo e fertilizante da companhia só saem por aplicação.",
    fix: null,
  },
  possible_duplicate: {
    text: "Possível duplicado de outro ticket. Confira antes de lançar.",
    short: "possível duplicado de outro ticket.",
    fix: null,
  },
  [NOTE_HAS_PURCHASE]: {
    text: "O ticket não entrou porque a nota dele já tinha uma compra de insumos, que dá entrada no estoque. Para ele entrar, desligue a nota (na página da nota, “Mais ações” e “Desligar do ticket”) e depois relance.",
    short: "a nota do ticket já tinha uma compra de insumos, que dá entrada no estoque.",
    fix: "note",
  },
};

const ASK_TO_UNTIE =
  "O ticket não entrou porque a nota dele já tinha uma compra de insumos, que dá entrada no estoque. Para ele entrar, peça a quem pode editar notas para desligar a nota do ticket e depois relance.";

const OWN_GRAIN_REFUSAL: Omit<RejectionCause, "code"> = {
  text: "O estoque recusou este ticket pela regra antiga, quando o estoque da companhia não podia ficar negativo. Se o grão saiu mesmo, relance o ticket: ele entra no estoque e, se faltar grão, o estoque da companhia fica negativo com um aviso em Estoque.",
  short: "o estoque da companhia não podia ficar negativo (regra antiga).",
  fix: null,
};

const OWN_STOCK_REFUSAL: Omit<RejectionCause, "code"> = {
  text: "O estoque da companhia não tem essa quantidade. Depois de lançada a entrada que faltou, relance o ticket.",
  short: "o estoque da companhia não tinha essa quantidade.",
  fix: null,
};

const MANUAL_REJECTIONS: Readonly<Record<string, Omit<RejectionCause, "code">>> = {
  application_required: {
    text: "Defensivo e fertilizante da companhia só saem por aplicação no talhão. Se for venda ou devolução ao fornecedor, corrija o ticket e informe o comprador; se foi usado na lavoura, registre a aplicação.",
    short: "defensivo e fertilizante da companhia só saem por aplicação.",
    fix: "manual",
  },
  product_not_found: {
    text: "O produto do ticket não existe mais no estoque. Corrija o ticket, escolha outro produto e relance.",
    short: "o produto do ticket não existia mais no estoque.",
    fix: "manual",
  },
  product_unit_not_kilogram: {
    text: "O produto do ticket não é medido em quilos. Corrija o ticket, escolha um produto em quilos e relance.",
    short: "o produto do ticket não era medido em quilos.",
    fix: "manual",
  },
  owner_not_found: {
    text: "O produtor do ticket não existe mais no sistema. Corrija o ticket, escolha outro produtor e relance.",
    short: "o produtor do ticket não existia mais no sistema.",
    fix: "manual",
  },
};

const UNKNOWN_REJECTION =
  "O estoque recusou este ticket. Tente relançar; se recusar de novo, avise quem cuida do sistema.";

export const SALE_HAS_NOTE =
  "A venda deste ticket tem nota fiscal autorizada ou em processamento. Cancele a nota antes de desfazer o lançamento.";

const REVERSAL_REJECTIONS: Readonly<Record<string, string>> = {
  [PERIOD_CLOSED]:
    "O mês deste lançamento estava fechado no financeiro. Se já foi reaberto, tente de novo.",
  product_not_found: "O produto deste ticket não existe mais no estoque.",
  movement_not_found: "O estoque não achou o movimento deste ticket. Avise quem cuida do sistema.",
  title_has_settlements:
    "A conta da venda ou da retirada deste ticket tem baixa. Estorne a baixa na conta e desfaça o lançamento de novo.",
  sale_invoiced: SALE_HAS_NOTE,
  invalid: "O estoque não conseguiu desfazer este lançamento. Avise quem cuida do sistema.",
};

const UNKNOWN_REVERSAL_REJECTION = "O estoque recusou desfazer o lançamento.";

export const REFUSED_BEFORE = "O estoque recusou este ticket antes";

export function rejectionCause(
  code: string,
  ticket?: Pick<Ticket, "product" | "participants" | "origin" | "manual">,
  canUntieNote = true,
): RejectionCause {
  if (code === NOTE_HAS_PURCHASE && !canUntieNote) return { ...REJECTIONS[code], text: ASK_TO_UNTIE, code: null };
  if (code === "insufficient_stock" && ticket) {
    if (participantOf(ticket, "producer")?.own_stock) {
      return { ...(isGrainTicket(ticket) ? OWN_GRAIN_REFUSAL : OWN_STOCK_REFUSAL), code: null };
    }
  }
  const manual = ticket && isManualTicket(ticket) && Object.hasOwn(MANUAL_REJECTIONS, code) ? MANUAL_REJECTIONS[code] : undefined;
  if (manual) return { ...manual, code: null };
  const known = Object.hasOwn(REJECTIONS, code) ? REJECTIONS[code] : undefined;
  if (known) return { ...known, code: null };
  return { text: UNKNOWN_REJECTION, short: null, fix: null, code };
}

export function reversalRejection(
  code: string,
  closedMonth: string | null = null,
  canRegister = true,
): { text: string; code: string | null } {
  if (code === "insufficient_stock") {
    return {
      text: `O estoque já não tem a quantidade deste ticket. Por exemplo, o grão já foi vendido. ${missingStockText(canRegister)}`,
      code: null,
    };
  }
  if (code === PERIOD_CLOSED && closedMonth) {
    return { text: `${closedMonthText(closedMonth)} Depois, tente de novo.`, code: null };
  }
  const known = Object.hasOwn(REVERSAL_REJECTIONS, code) ? REVERSAL_REJECTIONS[code] : undefined;
  return known ? { text: known, code: null } : { text: UNKNOWN_REVERSAL_REJECTION, code };
}

export function refusedBeforeText(
  code: string,
  ticket?: Pick<Ticket, "product" | "participants" | "origin" | "manual">,
): string {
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

export const OWN_GRAIN_LEAVES = "O estoque da companhia pode ficar negativo, e a carga vira venda.";

export function takesOwnGrain(ticket: Pick<Ticket, "direction" | "product" | "participants">): boolean {
  return (
    ticket.direction === "outbound" &&
    isGrainTicket(ticket) &&
    participantOf(ticket, "producer")?.own_stock === true
  );
}

export function decimalWithComma(value: string | null): string | null {
  return value === null ? null : value.replace(".", ",");
}

export function discountsTotal(ticket: Pick<Ticket, "discounts">): number {
  return ticket.discounts.reduce((sum, discount) => sum + (kgDecimalToGrams(discount.weight_kg) ?? 0), 0);
}

export function hasNoDiscount(ticket: Pick<Ticket, "discounts">): boolean {
  return discountsTotal(ticket) === 0;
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
