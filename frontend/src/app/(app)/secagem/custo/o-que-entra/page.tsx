import type { Metadata } from "next";

import { CostItemsPage } from "@/features/drying/components/cost-items-form";

export const metadata: Metadata = { title: "O que entra no custo da secagem" };

export default function DryingCostItemsRoute() {
  return <CostItemsPage />;
}
