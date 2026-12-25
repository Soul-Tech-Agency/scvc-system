"use client";

import { TaskPurchaseNotice } from "@/features/procurement/components/task-purchase-notice";
import { MyTasksPage } from "@/features/tasks/components/my-tasks-page";

export function MyTasksRouteView() {
  return (
    <MyTasksPage
      renderPurchaseNotice={(task) => <TaskPurchaseNotice taskId={task.id} responsible={task.caller_is_responsible} />}
    />
  );
}
