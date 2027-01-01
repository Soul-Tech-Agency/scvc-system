"use client";

import { areInputReceiptsActive, useFinanceSettings } from "@/features/finance/api/settings";
import { CategorySelect } from "@/features/finance/components/category-select";
import { PurchaseRequestsPage } from "@/features/procurement/components/purchase-requests-page";
import { useCan } from "@/lib/account/active-company-context";

export function PurchaseRequestsRouteView() {
  const settings = useFinanceSettings({ enabled: useCan("input_purchase:create") });
  return (
    <PurchaseRequestsPage
      renderCategory={(field) => <CategorySelect {...field} kind="expense" />}
      receiptsActive={areInputReceiptsActive(settings.data)}
    />
  );
}
