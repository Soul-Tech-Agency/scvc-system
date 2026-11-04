import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { SalesPage } from "@/features/finance/components/sales-page";

export const metadata: Metadata = { title: "Vendas" };

export default function SalesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <SalesPage />
      </Suspense>
    </FreshPage>
  );
}
