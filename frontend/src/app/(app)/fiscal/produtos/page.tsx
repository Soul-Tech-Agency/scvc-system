import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ProductTaxesPage } from "@/features/fiscal/components/product-taxes-page";

export const metadata: Metadata = { title: "Dados fiscais dos produtos" };

export default function ProductTaxesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <ProductTaxesPage />
    </Suspense>
  );
}
