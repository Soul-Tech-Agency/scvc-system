import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { CategoriesPage } from "@/features/finance/components/categories-page";

export const metadata: Metadata = { title: "Categorias" };

export default function CategoriesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={5} />}>
        <CategoriesPage />
      </Suspense>
    </FreshPage>
  );
}
