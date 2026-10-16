import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ProductsPage } from "@/features/inventory/components/products-page";

export const metadata: Metadata = { title: "Produtos" };

export default function ProductsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <ProductsPage />
    </Suspense>
  );
}
