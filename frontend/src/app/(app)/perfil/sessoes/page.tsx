import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { SessionsPage } from "@/features/auth/components/sessions-page";

export const metadata: Metadata = { title: "Minhas sessões" };

export default function SessionsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <SessionsPage />
      </Suspense>
    </FreshPage>
  );
}
