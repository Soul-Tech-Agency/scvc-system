import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { AssistantApprovalPage } from "@/features/assistant-approval/components/assistant-approval-page";

export const metadata: Metadata = { title: "Aprovar pedido do assistente" };

export default function AssistantApprovalRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <AssistantApprovalPage />
      </Suspense>
    </FreshPage>
  );
}
