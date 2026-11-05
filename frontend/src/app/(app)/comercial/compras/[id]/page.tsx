import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { PurchasePage } from "@/features/finance/components/purchase-page";

export const metadata: Metadata = { title: "Compra" };

export default async function PurchaseRoute({ params }: PageProps<"/comercial/compras/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <PurchasePage id={id} />
      </GrainMerchantOnly>
    </FreshPage>
  );
}
