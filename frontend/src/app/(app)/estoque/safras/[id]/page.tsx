import type { Metadata } from "next";

import { HarvestEditPage } from "@/features/inventory/components/harvest-form";

export const metadata: Metadata = { title: "Safra" };

export default async function HarvestRoute({ params }: PageProps<"/estoque/safras/[id]">) {
  const { id } = await params;
  return <HarvestEditPage id={id} />;
}
