import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { TransactionsPage } from "@/features/finance/components/transactions-page";

export const metadata: Metadata = { title: "Lançamentos" };

export default function TransactionsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <TransactionsPage />
      </Suspense>
    </FreshPage>
  );
}
