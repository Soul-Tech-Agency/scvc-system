import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { SalesPage } from "@/features/finance/components/sales-page";

export const metadata: Metadata = { title: "Vendas" };

export default function SalesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <SalesPage />
    </Suspense>
  );
}
