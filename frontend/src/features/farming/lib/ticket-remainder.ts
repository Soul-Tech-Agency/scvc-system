import type { GrainMerchantTicket } from "../api/harvest-records";

export type TicketRemainder = {
  uses: GrainMerchantTicket["uses"];
  net: number | null;
  final: number | null;
};

/** What is left of the ticket for this colheita; `null` when nothing is left or the uses can't be read. */
export function ticketRemainder(
  ticket: Pick<GrainMerchantTicket, "net_grams" | "final_grams" | "used" | "uses">,
  recordId?: string,
): TicketRemainder {
  const uses = ticket.uses.filter((use) => use.harvest_record_id !== recordId);
  if (ticket.used && ticket.uses.length === 0) return { uses, net: null, final: null };
  const net = uses.reduce((left, use) => left - use.net_grams, ticket.net_grams);
  const final = Math.min(
    net,
    uses.reduce((left, use) => left - use.final_grams, ticket.final_grams),
  );
  return final > 0 ? { uses, net, final } : { uses, net: null, final: null };
}
