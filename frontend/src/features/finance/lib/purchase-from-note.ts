import { maskNcm } from "@/lib/fiscal-formats";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { formatDecimalString } from "@/lib/number-text";
import { formatQuantity } from "@/lib/units";

import type { PurchaseDraft } from "../api/purchases";
import { brasiliaParts } from "./moment";
import type { PurchaseTicket } from "./purchase-from-ticket";

type DraftNote = PurchaseDraft["note"];
type DraftItem = Pick<PurchaseDraft["items"][number], "quantity" | "unit" | "unit_price">;
type DescribedItem = PurchaseDraft["items"][number];

export const NOTE_HAS_PURCHASE = "invoice_has_purchase";
export const NOTE_HAS_TITLE = "invoice_has_title";
export const NOTE_IN_USE_CODES: readonly string[] = [
  NOTE_HAS_PURCHASE,
  NOTE_HAS_TITLE,
  "invoice_linked_to_title",
  "invoice_operation_has_title",
];

const LAST_MINUTE = "23:59";

const FUTURE_DELIVERY_TEXTS: Partial<Record<string, string>> = {
  invoice:
    "Esta é uma nota de venda para entrega futura: a mercadoria vem depois, em outras notas. Para a dívida não entrar duas vezes, ela não vira conta aqui. Registre a compra de insumos (a conta nasce dela) ou, se for grão, o contrato. O que não é do estoque, lance em Contas a pagar.",
  trip: "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para a dívida não entrar duas vezes, ela não vira conta. Se a compra ainda não está no sistema, registre a compra.",
};

function issuedMoment({ issued_at, issued_on }: DraftNote): { date: string; time: string | null } {
  const moment = issued_at ? brasiliaParts(issued_at) : null;
  return moment && moment.date <= issued_on ? moment : { date: issued_on, time: null };
}

export function noteMoment(note: DraftNote): { date: string | null; time: string | null } {
  if (note.late) return { date: null, time: null };
  const { date, time } = issuedMoment(note);
  return { date, time: time ?? (note.issued_at ? LAST_MINUTE : null) };
}

export function filledByNoteText(
  { number }: DraftNote,
  ticket: PurchaseTicket | null,
  nothingSaved: boolean,
  action: "registrar" | "salvar" = "registrar",
): string {
  const filled = `Preenchido pela nota ${number}${ticket ? ` e pelo ticket ${ticket.code}` : ""}.`;
  return nothingSaved ? `${filled} Confira antes de ${action}: nada foi salvo ainda.` : filled;
}

export function amountText({ quantity, unit, unit_price }: DraftItem): string {
  const price = formatDecimalString(unit_price, { minDecimals: 2, maxDecimals: 10 });
  return `${formatDecimalString(quantity, { maxDecimals: 4 })} ${unit} a R$\u00a0${price}`;
}

export function noteItemText(item: DescribedItem): string {
  return `${item.description} · ${amountText(item)}`;
}

export function unreadableItemsText({ note, items_state }: Pick<PurchaseDraft, "note" | "items_state">): string {
  const text = `Os itens desta nota não puderam ser lidos. Total da nota: ${formatMoney(note.total)}.`;
  return items_state === "unreadable" ? `${text} Confira se é uma venda para você antes de registrar.` : text;
}

export function futureDeliveryText({ future_delivery }: Pick<PurchaseDraft, "future_delivery">): string | null {
  return FUTURE_DELIVERY_TEXTS[future_delivery ?? ""] ?? null;
}

function withTicketText(noted: string | null, onTicket: string | null): string | null {
  return [noted, onTicket].filter(Boolean).join(" ") || null;
}

export function noteProducerText(
  { producer, issuer_name }: Pick<PurchaseDraft, "producer" | "issuer_name">,
  chosen: string | null,
  ticket: PurchaseTicket | null = null,
): string | null {
  let noted: string | null = `Na nota: ${issuer_name}.`;
  if (producer !== null && producer.id === chosen) noted = null;
  else if (producer === null && chosen === null) noted = `O emitente da nota não está cadastrado: ${issuer_name}.`;
  return withTicketText(noted, ticket && ticket.producer !== chosen ? `No ticket: ${ticket.producerName}.` : null);
}

export function noteProductText(
  { product, items }: PurchaseDraft,
  chosen: string | null,
  ticket: PurchaseTicket | null = null,
): string | null {
  let noted: string | null = null;
  if (items.length === 1 && (product === null || product.id !== chosen)) {
    const [{ description, ncm }] = items;
    noted = `Na nota: ${description}${ncm ? `, NCM ${maskNcm(ncm)}` : ""}.`;
  }
  return withTicketText(noted, ticket && ticket.product !== chosen ? `No ticket: ${ticket.productName}.` : null);
}

export function noteQuantityText(
  { quantity, items }: PurchaseDraft,
  ticket: PurchaseTicket | null = null,
): string | null {
  const noted = quantity === null && items.length === 1 ? `Na nota: ${amountText(items[0])}.` : null;
  if (ticket === null || ticket.quantity === null) return noted;
  const weighed = `Peso final do ticket ${ticket.code}: ${formatQuantity(ticket.quantity, "kg")}`;
  if (quantity === null) return withTicketText(noted, `${weighed}.`);
  const difference = ticket.quantity - quantity;
  const against =
    difference === 0
      ? ""
      : `, ${formatQuantity(Math.abs(difference), "kg")} a ${difference > 0 ? "mais" : "menos"}`;
  return `Peso na nota: ${formatQuantity(quantity, "kg")}. ${weighed}${against}.`;
}

export function draftWithTicket(
  { producer, product }: PurchaseDraft,
  ticket: PurchaseTicket | null,
): { producer: string | null; product: string | null } {
  const noted = { producer: producer?.id ?? null, product: product?.id ?? null };
  if (ticket === null) return noted;
  return {
    producer: ticket.producer === noted.producer ? noted.producer : null,
    product: noted.product === null || noted.product === ticket.product ? ticket.product : null,
  };
}

export function lateNoteText(note: DraftNote, datedToday: boolean): string | null {
  if (!note.late) return null;
  const { date, time } = issuedMoment(note);
  const issued = [formatCalendarDate(date), time].filter(Boolean).join(", ");
  const closed = `A nota é de ${issued}. O mês ${formatYearMonth(note.issued_on.slice(0, 7))} está fechado`;
  return datedToday ? `${closed}: a compra sai com a data de hoje.` : `${closed}.`;
}

export function noteTotalText(
  { total }: DraftNote,
  value: number | null,
  record: "esta compra" | "este contrato" = "esta compra",
): string | null {
  if (value === null || value === total) return null;
  const difference = `${formatMoney(Math.abs(total - value))} a ${total > value ? "mais" : "menos"}`;
  return `O total da nota é ${formatMoney(total)}: ${difference} que ${record}.`;
}
