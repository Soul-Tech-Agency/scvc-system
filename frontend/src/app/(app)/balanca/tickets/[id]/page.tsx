import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TicketRouteView } from "./ticket-route-view";

export const metadata: Metadata = { title: "Ticket" };

export default async function TicketRoute({ params }: PageProps<"/balanca/tickets/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TicketRouteView id={id} />
    </FreshPage>
  );
}
