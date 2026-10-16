import type { Metadata } from "next";

import { PartnerEditPage } from "@/features/party/components/partner-form";

export const metadata: Metadata = { title: "Parceiros" };

export default async function PartnerEditRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <PartnerEditPage id={id} />;
}
