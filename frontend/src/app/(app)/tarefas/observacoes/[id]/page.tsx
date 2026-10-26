import type { Metadata } from "next";

import { ObservationPage } from "@/features/tasks/components/observation-page";

export const metadata: Metadata = { title: "Observação" };

export default async function ObservationRoute({ params }: PageProps<"/tarefas/observacoes/[id]">) {
  const { id } = await params;
  return <ObservationPage id={id} />;
}
