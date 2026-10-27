import type { Metadata } from "next";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { HarvestClosingPage } from "@/features/finance/components/harvest-closing-page";

export const metadata: Metadata = { title: "Fechamento da safra" };

export default async function HarvestClosingRoute({ params }: PageProps<"/comercial/fechamentos-de-safra/[id]">) {
  const { id } = await params;
  return (
    <GrainMerchantOnly>
      <HarvestClosingPage id={id} />
    </GrainMerchantOnly>
  );
}
