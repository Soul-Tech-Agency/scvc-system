import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ShareholderPositionPage } from "@/features/finance/components/shareholder-position-page";
import { PartnerSectionNav } from "@/features/party/components/partner-section-nav";

export const metadata: Metadata = { title: "Posição do sócio" };

export default async function ShareholderPositionRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return (
    <FreshPage>
      <ShareholderPositionPage partnerId={id} nav={<PartnerSectionNav partnerId={id} current="position" />} />
    </FreshPage>
  );
}
