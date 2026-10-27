import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { AssistantConnectionsPage } from "@/features/auth/components/assistant-connections-page";

export const metadata: Metadata = { title: "Assistentes conectados" };

export default function AssistantConnectionsRoute() {
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <AssistantConnectionsPage />
    </Suspense>
  );
}
