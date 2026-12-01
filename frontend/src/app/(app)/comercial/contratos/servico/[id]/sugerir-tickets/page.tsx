import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { TicketSuggestionsPage } from "@/features/finance/service-contracts/components/ticket-suggestions-page";

export const metadata: Metadata = { title: "Sugerir tickets" };

export default async function TicketSuggestionsPageRoute({ params }: PageProps<"/comercial/contratos/servico/[id]/sugerir-tickets">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <TicketSuggestionsPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
