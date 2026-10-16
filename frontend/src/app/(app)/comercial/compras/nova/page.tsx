import type { Metadata } from "next";
import { Suspense } from "react";

import { PurchaseFormPage } from "@/features/finance/components/purchase-form";

export const metadata: Metadata = { title: "Registrar compra" };

export default function PurchaseCreateRoute() {
  return (
    <Suspense>
      <PurchaseFormPage />
    </Suspense>
  );
}
