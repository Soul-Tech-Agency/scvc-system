import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { TasksPage } from "@/features/tasks/components/tasks-page";

export const metadata: Metadata = { title: "Tarefas" };

export default function TasksRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <TasksPage />
    </Suspense>
  );
}
