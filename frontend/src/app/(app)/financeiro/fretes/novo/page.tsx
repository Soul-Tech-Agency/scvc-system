import type { Metadata } from "next";
import { Suspense } from "react";

import { FreightCreatePage } from "@/features/finance/components/freight-form";

export const metadata: Metadata = { title: "Registrar frete" };

export default function FreightCreateRoute() {
  return (
    <Suspense>
      <FreightCreatePage />
    </Suspense>
  );
}
