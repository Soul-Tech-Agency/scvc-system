import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ChargesPage } from "@/features/payroll/components/charges-page";

export const metadata: Metadata = { title: "Encargos" };

export default function ChargesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <ChargesPage />
      </Suspense>
    </FreshPage>
  );
}
