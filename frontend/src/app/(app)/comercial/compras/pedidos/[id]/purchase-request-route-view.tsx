"use client";

import { CategorySelect } from "@/features/finance/components/category-select";
import { PurchaseRequestPage } from "@/features/procurement/components/purchase-request-page";

export function PurchaseRequestRouteView({ id }: { id: string }) {
  return <PurchaseRequestPage id={id} renderCategory={(field) => <CategorySelect {...field} kind="expense" />} />;
}
