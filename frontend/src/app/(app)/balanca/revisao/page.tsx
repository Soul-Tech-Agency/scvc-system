import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ScaleReviewPage } from "@/features/weighing/components/scale-review-page";

export const metadata: Metadata = { title: "Balança: para revisar" };

export default function ScaleReviewRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ScaleReviewPage />
      </Suspense>
    </FreshPage>
  );
}
