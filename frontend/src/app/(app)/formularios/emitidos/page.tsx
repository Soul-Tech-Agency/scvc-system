import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { IssuedListPage } from "@/features/printable_forms/components/issued/issued-list-page";

export const metadata: Metadata = { title: "Formulários emitidos" };

export default function IssuedListRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
        <IssuedListPage />
      </Suspense>
    </FreshPage>
  );
}
