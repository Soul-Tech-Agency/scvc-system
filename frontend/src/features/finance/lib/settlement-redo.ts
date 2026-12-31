import { formatCalendarDate } from "@/lib/formatters";

import { REFUND_SETTLEMENT } from "../shared-accounts/intercompany";
import type { Settlement } from "../api/settlements";
import type { TitleDetail } from "../api/titles";
import { takesNothingMore, type UndoneBill } from "./no-longer-owed";

export const REDO_TEXTS = {
  row: "Corrigir",
  action: "Corrigir a baixa",
  confirm: "Estornar e lançar de novo",
  next: "Em seguida abre a nova baixa, já preenchida. Enquanto ela não for registrada, a conta fica em aberto.",
  undone: "A operação desta conta foi desfeita: a baixa não pode ser corrigida, só estornada.",
  notHere: "Essa baixa não está nesta conta.",
  proofsFailed: "A baixa foi registrada, mas o comprovante anterior não foi anexado a ela. Anexe na conta.",
};

export function redoNotice(settlement: Pick<Settlement, "settled_on">): string {
  return `A baixa de ${formatCalendarDate(settlement.settled_on)} já foi estornada. Enquanto você não registrar a nova, a conta fica em aberto.`;
}

export function redoTitle(settlement: Pick<Settlement, "settled_on">): string {
  return `Estornar a baixa de ${formatCalendarDate(settlement.settled_on)} e lançar de novo?`;
}

export function keepProofsLabel(count: number): string {
  return count === 1
    ? "Anexar à nova baixa o comprovante da baixa estornada"
    : `Anexar à nova baixa os ${count} comprovantes da baixa estornada`;
}

export function settlementActionName(
  verb: string,
  settlement: Pick<Settlement, "id" | "settled_on" | "installment_number">,
  all: readonly Pick<Settlement, "id" | "settled_on">[],
): string {
  const base = `${verb} de ${formatCalendarDate(settlement.settled_on)}`;
  const sameDate = all.some((other) => other.id !== settlement.id && other.settled_on === settlement.settled_on);
  return sameDate ? `${base}, parcela ${settlement.installment_number}` : base;
}

const CLOSED_BY_THE_LAST_REVERSAL: readonly string[] = ["purchase", "input_purchase", "withdrawal", "sale", "sale_allocation"];

export function closesWhenReversed(title: Pick<TitleDetail, "origin" | "origin_status"> & UndoneBill): boolean {
  if (takesNothingMore(title)) return true;
  return title.origin_status === "reverted" && CLOSED_BY_THE_LAST_REVERSAL.includes(title.origin);
}

export function canRedoSettlement(
  settlement: Pick<Settlement, "kind" | "offset" | "card" | "both_sides"> & { offset_purpose?: string | null },
): boolean {
  return !settlement.both_sides && settlement.offset_purpose !== REFUND_SETTLEMENT && settlement.card?.kind !== "credit" && settlement.kind !== "offset" && settlement.kind !== "intercompany" && settlement.offset === null;
}
