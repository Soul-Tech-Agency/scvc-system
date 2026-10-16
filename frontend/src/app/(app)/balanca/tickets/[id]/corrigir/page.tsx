import type { Metadata } from "next";

import { TicketCorrectionPage } from "@/features/weighing/components/ticket-correction-page";

export const metadata: Metadata = { title: "Corrigir ticket" };

export default async function TicketCorrectionRoute({
  params,
}: PageProps<"/balanca/tickets/[id]/corrigir">) {
  const { id } = await params;
  return <TicketCorrectionPage id={id} />;
}
