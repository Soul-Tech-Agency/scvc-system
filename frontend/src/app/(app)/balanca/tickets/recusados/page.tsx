import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RefusedLoadsPage } from "@/features/weighing/components/refused-loads-page";

export const metadata: Metadata = { title: "Cargas recusadas" };

export default function RefusedLoadsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <RefusedLoadsPage />
      </Suspense>
    </FreshPage>
  );
}
