import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { DryersPage } from "@/features/drying/components/dryers-page";

export const metadata: Metadata = { title: "Secadores" };

export default function DryersRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <DryersPage />
      </Suspense>
    </FreshPage>
  );
}
