import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { TicketsPage } from "@/features/weighing/components/tickets-page";

export const metadata: Metadata = { title: "Tickets" };

export default function TicketsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <TicketsPage />
    </Suspense>
  );
}
