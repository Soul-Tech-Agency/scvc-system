import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ChargeProfilePage } from "@/features/payroll/components/charge-profile-page";

export const metadata: Metadata = { title: "Encargos do empregador" };

export default function ChargeProfileRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={10} mobileRows={8} />}>
        <ChargeProfilePage />
      </Suspense>
    </FreshPage>
  );
}
