import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { HarvestEditPage } from "@/features/inventory/components/harvest-form";

export const metadata: Metadata = { title: "Safra" };

export default async function HarvestRoute({ params }: PageProps<"/estoque/safras/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <HarvestEditPage id={id} />
    </FreshPage>
  );
}
