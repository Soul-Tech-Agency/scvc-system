import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";

import { PurchaseRequestsRouteView } from "./purchase-requests-route-view";

export const metadata: Metadata = { title: "Pedidos de compra" };

export default function PurchaseRequestsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <PurchaseRequestsRouteView />
      </Suspense>
    </FreshPage>
  );
}
