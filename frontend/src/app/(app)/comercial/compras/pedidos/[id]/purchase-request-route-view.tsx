"use client";

import { areInputReceiptsActive, useFinanceSettings } from "@/features/finance/api/settings";
import { CategorySelect } from "@/features/finance/components/category-select";
import { PurchaseRequestPage } from "@/features/procurement/components/purchase-request-page";
import { useCan } from "@/lib/account/active-company-context";

export function PurchaseRequestRouteView({ id }: { id: string }) {
  const settings = useFinanceSettings({ enabled: useCan("input_purchase:create") });
  return (
    <PurchaseRequestPage
      id={id}
      renderCategory={(field) => <CategorySelect {...field} kind="expense" />}
      receiptsActive={areInputReceiptsActive(settings.data)}
    />
  );
}
