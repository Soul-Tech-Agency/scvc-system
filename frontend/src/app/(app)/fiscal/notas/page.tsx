import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { InvoicesPage } from "@/features/fiscal/components/invoices-page";

export const metadata: Metadata = { title: "Notas" };

export default function InvoicesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <InvoicesPage />
    </Suspense>
  );
}
