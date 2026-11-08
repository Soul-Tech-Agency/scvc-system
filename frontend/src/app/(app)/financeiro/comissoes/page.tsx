import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { CommissionsPage } from "@/features/finance/components/commissions-page";

export const metadata: Metadata = { title: "Comissões" };

export default function CommissionsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <CommissionsPage />
      </Suspense>
    </FreshPage>
  );
}
