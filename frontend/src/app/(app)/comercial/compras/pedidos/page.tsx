import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { PurchaseRequestsPage } from "@/features/procurement/components/purchase-requests-page";

export const metadata: Metadata = { title: "Pedidos de compra" };

export default function PurchaseRequestsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <PurchaseRequestsPage />
    </Suspense>
  );
}
