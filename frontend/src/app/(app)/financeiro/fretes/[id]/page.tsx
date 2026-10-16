import type { Metadata } from "next";

import { FreightEditPage } from "@/features/finance/components/freight-form";

export const metadata: Metadata = { title: "Frete" };

export default async function FreightRoute({ params }: PageProps<"/financeiro/fretes/[id]">) {
  const { id } = await params;
  return <FreightEditPage id={id} />;
}
