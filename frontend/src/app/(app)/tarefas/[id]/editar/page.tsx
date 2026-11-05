import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TaskEditPage } from "@/features/tasks/components/task-form";

export const metadata: Metadata = { title: "Editar tarefa" };

export default async function TaskEditRoute({ params }: PageProps<"/tarefas/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TaskEditPage id={id} />
    </FreshPage>
  );
}
