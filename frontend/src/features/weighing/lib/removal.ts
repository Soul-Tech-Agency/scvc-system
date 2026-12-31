import { formatDateTime } from "@/lib/formatters";

import type { Ticket } from "../api/tickets";

export function removalLine(ticket: Pick<Ticket, "deleted_at" | "removal">): string | null {
  const { removal } = ticket;
  if (!removal) return null;
  const who = removal.user_id === null ? "" : ` por ${removal.user_name ?? "um ex-membro"}`;
  const why = removal.reason === null ? "Sem motivo registrado." : `Motivo: ${removal.reason}`;
  return `Removido${who} em ${formatDateTime(ticket.deleted_at)}. ${why}`;
}
