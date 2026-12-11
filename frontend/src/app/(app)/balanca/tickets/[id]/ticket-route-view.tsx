"use client";

import { TicketPartnerContract } from "@/features/finance/partner-contracts/components/ticket-partner-contract";
import { TicketPartsPanel } from "@/features/finance/split/components/ticket-parts-panel";
import { TicketRevertPurchases } from "@/features/finance/split/components/ticket-revert-purchases";
import { TicketPage } from "@/features/weighing/components/ticket-page";

export function TicketRouteView({ id }: { id: string }) {
  return (
    <TicketPage
      id={id}
      renderExtra={(ticket) => <TicketPartnerContract ticket={ticket} />}
      renderSection={(ticket) => <TicketPartsPanel ticket={ticket} />}
      renderRevertFinance={(ticket, fallback) => <TicketRevertPurchases ticketId={ticket.id} fallback={fallback} />}
    />
  );
}
