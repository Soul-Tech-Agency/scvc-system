import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { AssistantConnectionsPage } from "@/features/auth/components/assistant-connections-page";

export const metadata: Metadata = { title: "Assistentes conectados" };

export default function AssistantConnectionsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <AssistantConnectionsPage />
      </Suspense>
    </FreshPage>
  );
}
