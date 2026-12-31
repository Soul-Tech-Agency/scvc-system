import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { ProducerWithholdingsPage } from "@/features/finance/components/producer-withholdings-page";
import { PartnerSectionNav } from "@/features/party/components/partner-section-nav";

export const metadata: Metadata = { title: "Parceiros" };

export default async function ProducerWithholdingsRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <ProducerWithholdingsPage partnerId={id} nav={<PartnerSectionNav partnerId={id} />} />
      </GrainMerchantOnly>
    </FreshPage>
  );
}
