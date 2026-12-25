"use client";

import { TaskQuotes } from "@/features/procurement/components/task-quotes";
import { TaskPage } from "@/features/tasks/components/task-page";

export function TaskRouteView({ id }: { id: string }) {
  return (
    <TaskPage
      id={id}
      renderPurchases={(task, onChange) => (
        <TaskQuotes
          task={{ id: task.id, title: task.title }}
          isOpen={task.status === "to_do" || task.status === "in_progress"}
          responsible={task.caller_is_responsible}
          onChange={onChange}
        />
      )}
    />
  );
}
