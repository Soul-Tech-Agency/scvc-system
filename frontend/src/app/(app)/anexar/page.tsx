import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { AssistantAttachPage } from "@/features/finance/attach/components/assistant-attach-page";

export const metadata: Metadata = { title: "Anexar" };

export default function AssistantAttachRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <AssistantAttachPage />
      </Suspense>
    </FreshPage>
  );
}
