import type { Metadata } from "next";
import { Suspense } from "react";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { LoadingState } from "@/components/shared/loading-state";
import { BoardPricesPage } from "@/features/finance/components/board-prices-page";

export const metadata: Metadata = { title: "Lousa" };

export default function BoardPricesRoute() {
  return (
    <GrainMerchantOnly>
      <Suspense fallback={<LoadingState />}>
        <BoardPricesPage />
      </Suspense>
    </GrainMerchantOnly>
  );
}
