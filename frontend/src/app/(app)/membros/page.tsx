import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { MembersPage } from "@/features/party/components/members-page";

export const metadata: Metadata = { title: "Membros" };

export default function MembersRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={5} mobileRows={5} />}>
        <MembersPage />
      </Suspense>
    </FreshPage>
  );
}
