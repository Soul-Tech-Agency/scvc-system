import { formatYearMonth } from "@/lib/month";
import { formatWeightKg } from "@/lib/units";

import type { ScaleChange } from "../api/scale-changes";
import type { Ticket } from "../api/tickets";

export const PERIOD_CLOSED = "period_closed";
export const MONTH_CLOSED = "month_closed";
export const REOPEN_TO_POST = "Reabra o mês para lançar.";
export const REOPEN_TO_APPLY = "Reabra o mês para aplicar a correção.";
export const ONLY_AN_OWNER_REOPENS = "Só um dono pode reabrir o mês.";
export const OWNER_REOPENS_TO_APPLY = "Um dono precisa reabrir o mês para aplicar a correção.";
export const MONTH_REOPENED =
  "Este ticket entra no estoque em instantes. Se ele pode ser o refeito de um ticket excluído na balança, entra depois que o antigo for revisado.";
export const REOPENED_TO_APPLY = "Já dá para aplicar a correção.";
export const REMOVED_IN_CLOSED_MONTH =
  "O mês deste ticket estava fechado, então o sistema não desfez nada sozinho.";

export function waitsForMonth(ticket: Pick<Ticket, "stock_status" | "stock_rejection">): boolean {
  return ticket.stock_status === "rejected" && ticket.stock_rejection === PERIOD_CLOSED;
}

export function waitingText(month: string): string {
  return `Este ticket é de ${formatYearMonth(month)}, que está fechado. Nada foi lançado no estoque nem na venda. Quando o mês for reaberto, ele entra sozinho.`;
}

export function heldByOldTicketText(oldCode: string, month: string | null): string {
  const held = `Este ticket pode ser o refeito do ticket ${oldCode}, excluído na balança. Enquanto ninguém decidir o ${oldCode} em “Exclusões”, este não entra no estoque.`;
  return month ? `${held} O mês ${formatYearMonth(month)} também está fechado.` : held;
}

export function revertWarning(month: string): string {
  return `O mês ${formatYearMonth(month)} está fechado. O estorno leva a data do lançamento, então um dono precisa reabrir o mês antes.`;
}

export function repostWarning(month: string): string {
  return `O mês ${formatYearMonth(month)} está fechado. Se você relançar agora, o ticket espera e entra sozinho quando o mês for reaberto.`;
}

export type WeighedChange = Pick<ScaleChange, "changes"> & {
  weights: Pick<Ticket, "gross_weight_kg" | "tare_weight_kg">;
};

function netWeights({ changes, weights }: WeighedChange): { before: string; after: string } | null {
  const sent = (field: "gross_weight_kg" | "tare_weight_kg") => {
    const change = changes.find((each) => each.field === field);
    return change ? Number(change.after) : null;
  };
  const gross = sent("gross_weight_kg");
  const tare = sent("tare_weight_kg");
  if (gross === null && tare === null) return null;
  const before = weights.gross_weight_kg - weights.tare_weight_kg;
  const after = (gross ?? weights.gross_weight_kg) - (tare ?? weights.tare_weight_kg);
  if (!Number.isFinite(after) || after === before) return null;
  return { before: formatWeightKg(before), after: formatWeightKg(after) };
}

export function heldChangeText(change: WeighedChange, month: string): string {
  const closed = `o mês ${formatYearMonth(month)} está fechado. Nada mudou no estoque nem na venda.`;
  const net = netWeights(change);
  return net
    ? `A balança corrigiu o peso deste ticket de ${net.before} para ${net.after}, mas ${closed}`
    : `A balança corrigiu este ticket, mas ${closed}`;
}
