import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { EditObservationPage } from "@/features/tasks/components/observation-form";

export const metadata: Metadata = { title: "Editar observação" };

export default async function EditObservationRoute({ params }: PageProps<"/tarefas/observacoes/[id]/editar">) {
  const { id } = await params;
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <EditObservationPage id={id} />
    </Suspense>
  );
}
