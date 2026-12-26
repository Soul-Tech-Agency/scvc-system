import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { CardPreviewPage } from "@/features/finance/components/card-preview-page";

export const metadata: Metadata = { title: "Conferir cartões" };

export default function CardPreviewRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={3} />}>
        <CardPreviewPage />
      </Suspense>
    </FreshPage>
  );
}
