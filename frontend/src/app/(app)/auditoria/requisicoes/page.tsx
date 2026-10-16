import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { RequestRecordsPage } from "@/features/audit/components/request-records-page";

export const metadata: Metadata = { title: "Registro de requisições" };

export default function RequestRecordsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <RequestRecordsPage />
    </Suspense>
  );
}
