import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { AreasPage } from "@/features/tasks/components/areas-page";

export const metadata: Metadata = { title: "Áreas e setores" };

export default function AreasRoute() {
  return (
    <FreshPage>
      <AreasPage />
    </FreshPage>
  );
}
