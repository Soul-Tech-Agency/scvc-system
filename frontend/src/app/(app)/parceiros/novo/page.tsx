import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { PartnerNewPage } from "@/features/party/components/partner-form";

export const metadata: Metadata = { title: "Novo parceiro" };

export default function PartnerNewRoute() {
  return (
    <FreshPage>
      <PartnerNewPage />
    </FreshPage>
  );
}
