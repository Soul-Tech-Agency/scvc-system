import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SectorEditPage } from "@/features/tasks/components/sector-form";

export const metadata: Metadata = { title: "Setor" };

export default async function SectorRoute({ params }: PageProps<"/tarefas/setores/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <SectorEditPage id={id} />
    </FreshPage>
  );
}
