import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { KindGate } from "@/components/shared/kind-gate";
import { LoadingState } from "@/components/shared/loading-state";
import { OldExitsPage } from "@/features/inventory/components/old-exits-page";

export const metadata: Metadata = { title: "Saídas antigas e a safra" };

export default function OldExitsRoute() {
  return (
    <FreshPage>
      <KindGate kinds={["grain_merchant"]}>
        <Suspense fallback={<LoadingState />}>
          <OldExitsPage />
        </Suspense>
      </KindGate>
    </FreshPage>
  );
}
