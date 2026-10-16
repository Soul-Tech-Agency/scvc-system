import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ProfilePage } from "@/features/fiscal/components/profile-page";

export const metadata: Metadata = { title: "Perfil fiscal" };

export default function FiscalProfileRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <ProfilePage />
    </Suspense>
  );
}
