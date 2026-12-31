import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { RoutineEditPage } from "@/features/tasks/components/routine-form";

export const metadata: Metadata = { title: "Rotina" };

export default async function RoutineRoute({ params }: PageProps<"/tarefas/rotinas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <RoutineEditPage id={id} />
    </FreshPage>
  );
}
