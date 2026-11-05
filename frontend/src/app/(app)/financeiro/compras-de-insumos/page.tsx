import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { InputPurchasesPage } from "@/features/finance/components/input-purchases-page";

export const metadata: Metadata = { title: "Compras de insumos" };

export default function InputPurchasesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <InputPurchasesPage />
      </Suspense>
    </FreshPage>
  );
}
