import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { CategoriesPage } from "@/features/finance/components/categories-page";

export const metadata: Metadata = { title: "Categorias" };

export default function CategoriesRoute() {
  return (
    <Suspense fallback={<LoadingState rows={6} mobileRows={5} />}>
      <CategoriesPage />
    </Suspense>
  );
}
