import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { DiscountAliasesPage } from "@/features/weighing/components/discount-aliases-page";

export const metadata: Metadata = { title: "Descontos da balança" };

export default function DiscountCodesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <DiscountAliasesPage />
    </Suspense>
  );
}
