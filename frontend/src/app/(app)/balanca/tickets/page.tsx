import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { TicketsPage } from "@/features/weighing/components/tickets-page";

export const metadata: Metadata = { title: "Tickets" };

export default function TicketsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <TicketsPage />
      </Suspense>
    </FreshPage>
  );
}
