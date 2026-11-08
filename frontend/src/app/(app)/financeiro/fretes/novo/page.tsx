import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { FreightCreatePage } from "@/features/finance/components/freight-form";

export const metadata: Metadata = { title: "Registrar frete" };

export default function FreightCreateRoute() {
  return (
    <FreshPage>
      <Suspense>
        <FreightCreatePage />
      </Suspense>
    </FreshPage>
  );
}
