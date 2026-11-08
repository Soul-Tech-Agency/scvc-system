import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ChangeRecordsPage } from "@/features/audit/components/change-records-page";

export const metadata: Metadata = { title: "Registro de alterações" };

export default function ChangeRecordsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ChangeRecordsPage />
      </Suspense>
    </FreshPage>
  );
}
