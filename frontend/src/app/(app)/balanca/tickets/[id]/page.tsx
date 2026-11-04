import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TicketPage } from "@/features/weighing/components/ticket-page";

export const metadata: Metadata = { title: "Ticket" };

export default async function TicketRoute({ params }: PageProps<"/balanca/tickets/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TicketPage id={id} />
    </FreshPage>
  );
}
