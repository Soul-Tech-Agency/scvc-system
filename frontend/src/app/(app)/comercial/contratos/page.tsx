import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ContractsPage } from "@/features/finance/components/contracts-page";

export const metadata: Metadata = { title: "Contratos" };

export default function ContractsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <ContractsPage />
    </Suspense>
  );
}
