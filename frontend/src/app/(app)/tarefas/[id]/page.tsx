import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TaskPage } from "@/features/tasks/components/task-page";

export const metadata: Metadata = { title: "Tarefa" };

export default async function TaskRoute({ params }: PageProps<"/tarefas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TaskPage id={id} />
    </FreshPage>
  );
}
