import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RequestRecordsPage } from "@/features/audit/components/request-records-page";

export const metadata: Metadata = { title: "Registro de requisições" };

export default function RequestRecordsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <RequestRecordsPage />
      </Suspense>
    </FreshPage>
  );
}
