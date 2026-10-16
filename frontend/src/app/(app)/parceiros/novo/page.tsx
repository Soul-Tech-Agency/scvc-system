import type { Metadata } from "next";

import { PartnerNewPage } from "@/features/party/components/partner-form";

export const metadata: Metadata = { title: "Novo parceiro" };

export default function PartnerNewRoute() {
  return <PartnerNewPage />;
}
