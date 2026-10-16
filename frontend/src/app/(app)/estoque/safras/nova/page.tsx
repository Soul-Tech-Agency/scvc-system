import type { Metadata } from "next";

import { HarvestCreatePage } from "@/features/inventory/components/harvest-form";

export const metadata: Metadata = { title: "Nova safra" };

export default function HarvestCreateRoute() {
  return <HarvestCreatePage />;
}
