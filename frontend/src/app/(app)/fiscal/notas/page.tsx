import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { InvoicesPage } from "@/features/fiscal/components/invoices-page";

export const metadata: Metadata = { title: "Notas" };

export default function InvoicesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <InvoicesPage />
      </Suspense>
    </FreshPage>
  );
}
