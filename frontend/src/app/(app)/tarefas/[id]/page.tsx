import type { Metadata } from "next";

import { TaskPage } from "@/features/tasks/components/task-page";

export const metadata: Metadata = { title: "Tarefa" };

export default async function TaskRoute({ params }: PageProps<"/tarefas/[id]">) {
  const { id } = await params;
  return <TaskPage id={id} />;
}
