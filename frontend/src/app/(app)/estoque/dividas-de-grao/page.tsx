import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { GrainDebtsPage } from "@/features/inventory/components/grain-debts-page";

export const metadata: Metadata = { title: "Dívidas de grão" };

export default function GrainDebtsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <GrainDebtsPage />
      </Suspense>
    </FreshPage>
  );
}
