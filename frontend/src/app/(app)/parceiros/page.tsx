import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { PartnersPage } from "@/features/party/components/partners-page";

export const metadata: Metadata = { title: "Parceiros" };

export default function PartnersRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <PartnersPage />
      </Suspense>
    </FreshPage>
  );
}
