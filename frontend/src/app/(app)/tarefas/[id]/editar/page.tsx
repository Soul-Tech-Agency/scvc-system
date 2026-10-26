import type { Metadata } from "next";

import { TaskEditPage } from "@/features/tasks/components/task-form";

export const metadata: Metadata = { title: "Editar tarefa" };

export default async function TaskEditRoute({ params }: PageProps<"/tarefas/[id]/editar">) {
  const { id } = await params;
  return <TaskEditPage id={id} />;
}
