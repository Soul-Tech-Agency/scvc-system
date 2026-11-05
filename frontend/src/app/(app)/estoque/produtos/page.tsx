import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ProductsPage } from "@/features/inventory/components/products-page";

export const metadata: Metadata = { title: "Produtos" };

export default function ProductsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ProductsPage />
      </Suspense>
    </FreshPage>
  );
}
