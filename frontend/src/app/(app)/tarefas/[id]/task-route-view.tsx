"use client";

import { areInputReceiptsActive, useFinanceSettings } from "@/features/finance/api/settings";
import { CategorySelect } from "@/features/finance/components/category-select";
import { TaskPurchaseNotice } from "@/features/procurement/components/task-purchase-notice";
import { TaskQuotes } from "@/features/procurement/components/task-quotes";
import { TaskPage } from "@/features/tasks/components/task-page";
import { useCan } from "@/lib/account/active-company-context";

export function TaskRouteView({ id }: { id: string }) {
  const settings = useFinanceSettings({ enabled: useCan("input_purchase:create") });
  return (
    <TaskPage
      id={id}
      renderPurchaseNotice={(task) => <TaskPurchaseNotice taskId={task.id} responsible={task.caller_is_responsible} />}
      renderPurchases={(task, onChange) => (
        <TaskQuotes
          task={{ id: task.id, title: task.title }}
          isOpen={task.status === "to_do" || task.status === "in_progress"}
          responsible={task.caller_is_responsible}
          renderCategory={(field) => <CategorySelect {...field} kind="expense" />}
          receiptsActive={areInputReceiptsActive(settings.data)}
          onChange={onChange}
        />
      )}
    />
  );
}
