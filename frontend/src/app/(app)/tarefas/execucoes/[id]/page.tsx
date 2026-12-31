import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { RoutineRunPage } from "@/features/tasks/components/routine-run-page";

export const metadata: Metadata = { title: "Rotina" };

export default async function RoutineRunRoute({ params }: PageProps<"/tarefas/execucoes/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <RoutineRunPage id={id} />
    </FreshPage>
  );
}
