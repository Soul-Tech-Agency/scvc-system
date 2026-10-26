import type { Metadata } from "next";

import { SectorEditPage } from "@/features/tasks/components/sector-form";

export const metadata: Metadata = { title: "Setor" };

export default async function SectorRoute({ params }: PageProps<"/tarefas/setores/[id]">) {
  const { id } = await params;
  return <SectorEditPage id={id} />;
}
