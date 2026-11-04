import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TicketCorrectionPage } from "@/features/weighing/components/ticket-correction-page";

export const metadata: Metadata = { title: "Corrigir ticket" };

export default async function TicketCorrectionRoute({
  params,
}: PageProps<"/balanca/tickets/[id]/corrigir">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TicketCorrectionPage id={id} />
    </FreshPage>
  );
}
