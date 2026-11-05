import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CostItemsPage } from "@/features/drying/components/cost-items-form";

export const metadata: Metadata = { title: "O que entra no custo da secagem" };

export default function DryingCostItemsRoute() {
  return (
    <FreshPage>
      <CostItemsPage />
    </FreshPage>
  );
}
