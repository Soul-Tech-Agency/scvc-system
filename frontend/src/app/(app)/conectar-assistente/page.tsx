import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { AssistantConsentPage } from "@/features/auth/components/assistant-consent-page";

export const metadata: Metadata = { title: "Conectar o assistente" };

export default function AssistantConsentRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <AssistantConsentPage />
      </Suspense>
    </FreshPage>
  );
}
