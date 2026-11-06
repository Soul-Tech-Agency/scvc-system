import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ProductAliasesPage } from "@/features/weighing/components/product-aliases-page";

export const metadata: Metadata = { title: "Produtos da balança" };

export default function ProductCodesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ProductAliasesPage />
      </Suspense>
    </FreshPage>
  );
}
