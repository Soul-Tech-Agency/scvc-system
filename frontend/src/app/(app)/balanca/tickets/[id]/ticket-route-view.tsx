"use client";

import { TicketPartnerContract } from "@/features/finance/partner-contracts/components/ticket-partner-contract";
import { TicketPage } from "@/features/weighing/components/ticket-page";

/** Route composition: the weighing ticket with the finance partner contract line under its status. */
export function TicketRouteView({ id }: { id: string }) {
  return <TicketPage id={id} renderExtra={(ticket) => <TicketPartnerContract ticket={ticket} />} />;
}
