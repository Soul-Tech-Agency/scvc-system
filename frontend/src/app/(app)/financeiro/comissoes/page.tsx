import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { CommissionsPage } from "@/features/finance/components/commissions-page";

export const metadata: Metadata = { title: "Comissões" };

export default function CommissionsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <CommissionsPage />
    </Suspense>
  );
}
