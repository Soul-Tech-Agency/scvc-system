import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { EncontroReviewsPage } from "@/features/finance/components/encontro-reviews-page";

export const metadata: Metadata = { title: "Encontros de contas para conferir" };

export default function EncontroReviewsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <EncontroReviewsPage />
      </Suspense>
    </FreshPage>
  );
}
