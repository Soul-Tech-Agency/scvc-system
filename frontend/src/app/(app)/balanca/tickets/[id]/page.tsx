import type { Metadata } from "next";

import { TicketPage } from "@/features/weighing/components/ticket-page";

export const metadata: Metadata = { title: "Ticket" };

export default async function TicketRoute({ params }: PageProps<"/balanca/tickets/[id]">) {
  const { id } = await params;
  return <TicketPage id={id} />;
}
