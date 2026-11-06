import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SectorCreatePage } from "@/features/tasks/components/sector-form";

export const metadata: Metadata = { title: "Novo setor" };

export default function NewSectorRoute() {
  return (
    <FreshPage>
      <SectorCreatePage />
    </FreshPage>
  );
}
