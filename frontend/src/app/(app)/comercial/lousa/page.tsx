import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { BoardPricesPage } from "@/features/finance/components/board-prices-page";

export const metadata: Metadata = { title: "Lousa" };

export default function BoardPricesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <BoardPricesPage />
    </Suspense>
  );
}
