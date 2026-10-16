import type { Metadata } from "next";

import { HarvestCostsPage } from "@/features/inventory/components/harvest-costs-page";

export const metadata: Metadata = { title: "Custos da safra" };

export default async function HarvestCostsRoute({ params }: PageProps<"/estoque/safras/[id]/custos">) {
  const { id } = await params;
  return <HarvestCostsPage id={id} />;
}
