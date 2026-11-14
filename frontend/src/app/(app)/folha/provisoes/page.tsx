import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ProvisionsPage } from "@/features/payroll/components/provisions-page";

export const metadata: Metadata = { title: "Provisões" };

export default function ProvisionsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={4} />}>
        <ProvisionsPage />
      </Suspense>
    </FreshPage>
  );
}
