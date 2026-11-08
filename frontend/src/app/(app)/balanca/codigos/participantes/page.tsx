import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ParticipantAliasesPage } from "@/features/weighing/components/participant-aliases-page";

export const metadata: Metadata = { title: "Participantes da balança" };

export default function ParticipantCodesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ParticipantAliasesPage />
      </Suspense>
    </FreshPage>
  );
}
