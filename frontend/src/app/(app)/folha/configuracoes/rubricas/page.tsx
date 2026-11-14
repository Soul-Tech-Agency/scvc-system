import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RubricsPage } from "@/features/payroll/components/rubrics-page";

export const metadata: Metadata = { title: "Rubricas" };

export default function RubricsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={6} />}>
        <RubricsPage />
      </Suspense>
    </FreshPage>
  );
}
