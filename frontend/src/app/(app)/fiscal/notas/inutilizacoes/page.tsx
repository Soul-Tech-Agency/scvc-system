import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { NumberVoidingsPage } from "@/features/fiscal/components/number-voidings-page";

export const metadata: Metadata = { title: "Inutilizações" };

export default function NumberVoidingsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <NumberVoidingsPage />
      </Suspense>
    </FreshPage>
  );
}
