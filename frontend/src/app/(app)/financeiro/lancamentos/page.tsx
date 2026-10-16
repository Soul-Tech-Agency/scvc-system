import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { TransactionsPage } from "@/features/finance/components/transactions-page";

export const metadata: Metadata = { title: "Lançamentos" };

export default function TransactionsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <TransactionsPage />
    </Suspense>
  );
}
