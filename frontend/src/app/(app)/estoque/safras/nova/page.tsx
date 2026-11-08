import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { HarvestCreatePage } from "@/features/inventory/components/harvest-form";

export const metadata: Metadata = { title: "Nova safra" };

export default function HarvestCreateRoute() {
  return (
    <FreshPage>
      <HarvestCreatePage />
    </FreshPage>
  );
}
