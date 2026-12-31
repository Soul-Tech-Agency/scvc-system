import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { SectorsPage } from "@/features/payroll/components/sectors-page";

export const metadata: Metadata = { title: "Setores" };

export default function SectorsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={5} mobileRows={5} />}>
        <SectorsPage />
      </Suspense>
    </FreshPage>
  );
}
