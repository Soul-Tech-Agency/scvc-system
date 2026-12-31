"use client";

import { TicketPartnerContract } from "@/features/finance/partner-contracts/components/ticket-partner-contract";
import { TieNoteDialog } from "@/features/fiscal/components/tie-note-dialog";
import { TicketPage } from "@/features/weighing/components/ticket-page";

export function TicketRouteView({ id }: { id: string }) {
  return (
    <TicketPage
      id={id}
      renderExtra={(ticket) => <TicketPartnerContract ticket={ticket} />}
      renderTieNote={(tieNote) => <TieNoteDialog {...tieNote} />}
    />
  );
}
