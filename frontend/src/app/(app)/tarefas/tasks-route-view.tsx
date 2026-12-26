"use client";

import { TaskPurchaseNotice } from "@/features/procurement/components/task-purchase-notice";
import { TasksPage } from "@/features/tasks/components/tasks-page";

export function TasksRouteView() {
  return (
    <TasksPage
      renderPurchaseNotice={(task) => <TaskPurchaseNotice taskId={task.id} responsible={task.caller_is_responsible} />}
    />
  );
}
