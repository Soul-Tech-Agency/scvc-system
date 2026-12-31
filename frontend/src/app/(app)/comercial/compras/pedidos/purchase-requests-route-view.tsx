"use client";

import { CategorySelect } from "@/features/finance/components/category-select";
import { PurchaseRequestsPage } from "@/features/procurement/components/purchase-requests-page";

export function PurchaseRequestsRouteView() {
  return <PurchaseRequestsPage renderCategory={(field) => <CategorySelect {...field} kind="expense" />} />;
}
