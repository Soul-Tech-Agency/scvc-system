import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { PartnersPage } from "@/features/party/components/partners-page";

export const metadata: Metadata = { title: "Parceiros" };

export default function PartnersRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <PartnersPage />
    </Suspense>
  );
}
