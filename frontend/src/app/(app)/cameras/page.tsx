import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { CamerasPage } from "@/features/monitoring/components/cameras-page";

export const metadata: Metadata = { title: "Câmeras" };

export default function CamerasRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={2} />}>
        <CamerasPage />
      </Suspense>
    </FreshPage>
  );
}
