import type { Metadata } from "next";

import { SectorCreatePage } from "@/features/tasks/components/sector-form";

export const metadata: Metadata = { title: "Novo setor" };

export default function NewSectorRoute() {
  return <SectorCreatePage />;
}
