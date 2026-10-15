import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { SessionsPage } from "@/features/auth/components/sessions-page";

export const metadata: Metadata = { title: "Minhas sessões" };

export default function SessionsRoute() {
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <SessionsPage />
    </Suspense>
  );
}
