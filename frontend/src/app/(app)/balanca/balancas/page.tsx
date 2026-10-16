import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ScalesPage } from "@/features/weighing/components/scales-page";

export const metadata: Metadata = { title: "Balanças" };

export default function ScalesRoute() {
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <ScalesPage />
    </Suspense>
  );
}
