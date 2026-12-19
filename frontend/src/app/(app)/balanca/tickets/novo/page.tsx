import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ManualTicketPage } from "@/features/weighing/components/manual-ticket-form";

export const metadata: Metadata = { title: "Novo ticket manual" };

export default function ManualTicketRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ManualTicketPage />
      </Suspense>
    </FreshPage>
  );
}
