import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { IntegrationKeysPage } from "@/features/auth/components/integration-keys-page";

export const metadata: Metadata = { title: "Chaves de integração" };

export default function IntegrationKeysRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <IntegrationKeysPage />
      </Suspense>
    </FreshPage>
  );
}
