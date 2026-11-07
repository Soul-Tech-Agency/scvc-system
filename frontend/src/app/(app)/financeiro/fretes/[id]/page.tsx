import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { FreightEditPage } from "@/features/finance/components/freight-form";

export const metadata: Metadata = { title: "Frete" };

export default async function FreightRoute({ params }: PageProps<"/financeiro/fretes/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <FreightEditPage id={id} />
    </FreshPage>
  );
}
