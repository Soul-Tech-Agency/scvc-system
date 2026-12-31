import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { KindGate } from "@/components/shared/kind-gate";
import { LoadingState } from "@/components/shared/loading-state";
import { FarmExitsPage } from "@/features/inventory/components/farm-exits-page";

export const metadata: Metadata = { title: "Saídas na cerealista" };

export default function FarmExitsRoute() {
  return (
    <FreshPage>
      <KindGate href="/estoque/saidas-na-cerealista">
        <Suspense fallback={<LoadingState />}>
          <FarmExitsPage />
        </Suspense>
      </KindGate>
    </FreshPage>
  );
}
