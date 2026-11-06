import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ProfilePage } from "@/features/fiscal/components/profile-page";

export const metadata: Metadata = { title: "Perfil fiscal" };

export default function FiscalProfileRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ProfilePage />
      </Suspense>
    </FreshPage>
  );
}
