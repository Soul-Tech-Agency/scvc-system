import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { MovementsPage } from "@/features/inventory/components/movements-page";

export const metadata: Metadata = { title: "Movimentos" };

export default function MovementsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <MovementsPage />
      </Suspense>
    </FreshPage>
  );
}
