import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { HarvestRecordPage } from "@/features/farming/components/harvest-record-form";

export const metadata: Metadata = { title: "Colheita" };

export default async function HarvestRecordRoute({ params }: PageProps<"/lavoura/colheitas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <HarvestRecordPage id={id} />
    </FreshPage>
  );
}
