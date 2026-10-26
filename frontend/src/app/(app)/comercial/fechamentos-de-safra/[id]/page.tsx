import type { Metadata } from "next";

import { HarvestClosingPage } from "@/features/finance/components/harvest-closing-page";

export const metadata: Metadata = { title: "Fechamento da safra" };

export default async function HarvestClosingRoute({ params }: PageProps<"/comercial/fechamentos-de-safra/[id]">) {
  const { id } = await params;
  return <HarvestClosingPage id={id} />;
}
