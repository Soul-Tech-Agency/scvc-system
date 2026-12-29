import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { PurchaseWithholdingPage } from "@/features/finance/components/purchase-withholding-form";

export const metadata: Metadata = { title: "Nota do produtor e impostos da compra" };

export default async function PurchaseWithholdingRoute({ params }: PageProps<"/comercial/compras/[id]/impostos">) {
  const { id } = await params;
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <PurchaseWithholdingPage id={id} />
      </GrainMerchantOnly>
    </FreshPage>
  );
}
