import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { StockBalancesPage } from "@/features/inventory/components/stock-balances-page";

export const metadata: Metadata = { title: "Saldos" };

export default function StockBalancesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <StockBalancesPage />
      </Suspense>
    </FreshPage>
  );
}
