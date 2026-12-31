import { isApiError } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { formatQuantity, formatWeightKg, kgDecimalToGrams } from "@/lib/units";

import type { CoveringExit, DoNotPostExit } from "../api/do-not-post";
import type { Ticket } from "../api/tickets";
import { REMOVED_PARTNER } from "./labels";
import { isManualTicket } from "./manual-ticket";
import { participantOf } from "./ticket-view";

export const EXIT_COVERS_TICKET = "exit_covers_ticket";
export const NO_BUYER = "Sem comprador";
const COVERABLE_STATUSES: readonly Ticket["stock_status"][] = ["awaiting_links", "rejected", "reverted", "posted"];

export type CoveredTicket = { id: string; code: string };

type ExitShown = Pick<DoNotPostExit, "code" | "occurred_at" | "partner_id" | "partner_name" | "quantity_kg">;

export function canBeCovered(
  ticket: Pick<
    Ticket,
    "origin" | "manual" | "direction" | "third_party" | "deleted_at" | "do_not_post" | "stock_status" | "product" | "participants"
  >,
): boolean {
  return (
    !isManualTicket(ticket) &&
    ticket.direction === "outbound" &&
    !ticket.third_party &&
    ticket.deleted_at === null &&
    !ticket.do_not_post &&
    COVERABLE_STATUSES.includes(ticket.stock_status) &&
    ticket.product !== null &&
    ticket.product.product_id !== null &&
    participantOf(ticket, "producer")?.own_stock === true
  );
}

export function exitKey(exit: Pick<CoveringExit, "covered_by" | "covered_by_id">): string {
  return `${exit.covered_by}:${exit.covered_by_id}`;
}

function buyerOf(exit: ExitShown): string | null {
  if (exit.partner_name !== null) return exit.partner_name;
  if (exit.partner_id !== null) return REMOVED_PARTNER;
  return exit.quantity_kg === null ? null : NO_BUYER;
}

export function exitWhenAndWho(exit: ExitShown): string {
  const buyer = buyerOf(exit);
  const date = formatDate(exit.occurred_at);
  return buyer === null ? date : `${date} · ${buyer}`;
}

export function exitKindAndQuantity(coveredBy: CoveringExit["covered_by"], exit: ExitShown): string {
  const kind = coveredBy === "movement" ? "Saída digitada" : `Ticket manual ${exit.code ?? ""}`.trim();
  return exit.quantity_kg === null ? kind : `${kind} · ${formatWeightKg(exit.quantity_kg)}`;
}

function othersOf(exit: CoveringExit): CoveringExit["covers"] {
  return exit.covers.filter((covered) => covered.ticket_id !== exit.moved_from_ticket_id);
}

export function exitLeftLine(exit: CoveringExit): string | null {
  const others = othersOf(exit);
  if (others.length === 0 || exit.free_kg === null) return null;
  const word = others.length === 1 ? "ticket" : "tickets";
  return `Sobram ${formatWeightKg(exit.free_kg)} (${word} ${others.map((covered) => covered.scale_code).join(", ")})`;
}

export function exitMoveLine(exit: CoveringExit): string | null {
  const moved = exit.covers.find((covered) => covered.ticket_id === exit.moved_from_ticket_id);
  return moved
    ? `Cobre o ticket ${moved.scale_code}, excluído na balança. Se escolher, a saída passa para este ticket.`
    : null;
}

export function differenceText(exit: CoveringExit): string | null {
  const grams = kgDecimalToGrams(exit.difference_kg);
  if (grams === null || grams === 0) return null;
  const amount = formatQuantity(Math.abs(grams), "kg");
  const compared =
    grams > 0
      ? "a mais que a saída digitada"
      : othersOf(exit).length > 0
        ? "a menos que o que sobra da saída"
        : "a menos que a saída digitada";
  return `O ticket tem ${amount} ${compared}. O estoque fica com o que foi digitado.`;
}

export type DuplicateLine = { ticketId: string; code: string; text: string };

export function duplicateLines(
  ticket: Pick<Ticket, "stock_status" | "do_not_post" | "possible_duplicates">,
): DuplicateLine[] {
  const marked = Boolean(ticket.do_not_post);
  if (!marked && ticket.stock_status === "skipped") return [];
  const inStock = ticket.stock_status === "posted" || ticket.stock_status === "requested";
  return (ticket.possible_duplicates ?? [])
    .filter((other) => !(marked && other.do_not_post))
    .map((other) => {
      const code = other.scale_code;
      const deleted = other.removed_at_scale ? " e excluído na balança" : "";
      const why = other.do_not_post ? "marcado “Não lançar”" : "do mesmo caminhão e dia, já no estoque";
      const text = marked
        ? `O ticket ${code}, da mesma carga, está indo ou já foi ao estoque. Se for a mesma carga, desfaça o lançamento dele.`
        : `Possível duplicado do ticket ${code}, ${why}${deleted}. ${
            inStock ? "Se for a mesma carga, desfaça o lançamento." : "Confira antes de lançar."
          }`;
      return { ticketId: other.ticket_id, code, text };
    });
}

export function detailOf(error: unknown, path: string): string | null {
  const details = isApiError(error) ? error.details.details : null;
  if (!Array.isArray(details)) return null;
  for (const item of details as unknown[]) {
    if (typeof item !== "object" || item === null || !("path" in item) || !("message" in item)) continue;
    if (item.path === path && typeof item.message === "string") return item.message;
  }
  return null;
}

export function coveredTicketOf(error: unknown): CoveredTicket | null {
  if (!isApiError(error) || error.code !== EXIT_COVERS_TICKET) return null;
  const id = detailOf(error, "ticket_id");
  const code = detailOf(error, "scale_code");
  return id !== null && code !== null ? { id, code } : null;
}
