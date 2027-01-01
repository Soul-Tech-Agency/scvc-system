"use client";

import { TicketPartnerContract } from "@/features/finance/partner-contracts/components/ticket-partner-contract";
import { TieNoteDialog } from "@/features/fiscal/components/tie-note-dialog";
import { noteImportFields } from "@/features/fiscal/lib/note-import-fields";
import { livePurchaseOf } from "@/features/fiscal/lib/note-purchase";
import type { PurchaseOfNote } from "@/features/weighing/api/ticket-note";
import { TicketPage } from "@/features/weighing/components/ticket-page";

const purchaseOfNote: PurchaseOfNote = (note) => {
  if (noteImportFields(note).purchase === undefined) return undefined;
  const purchase = livePurchaseOf(note);
  return purchase?.operation === "input_purchase" ? { id: null } : purchase;
};

export function TicketRouteView({ id }: { id: string }) {
  return (
    <TicketPage
      id={id}
      renderExtra={(ticket) => <TicketPartnerContract ticket={ticket} />}
      renderTieNote={(tieNote) => <TieNoteDialog {...tieNote} />}
      purchaseOfNote={purchaseOfNote}
    />
  );
}
