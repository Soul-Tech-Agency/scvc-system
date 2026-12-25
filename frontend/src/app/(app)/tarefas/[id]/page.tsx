import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";

import { TaskRouteView } from "./task-route-view";

export const metadata: Metadata = { title: "Tarefa" };

export default async function TaskRoute({ params }: PageProps<"/tarefas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TaskRouteView id={id} />
    </FreshPage>
  );
}
