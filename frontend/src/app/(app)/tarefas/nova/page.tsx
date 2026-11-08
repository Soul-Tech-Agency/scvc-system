import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { TaskCreatePage } from "@/features/tasks/components/task-form";

export const metadata: Metadata = { title: "Nova tarefa" };

export default function TaskCreateRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <TaskCreatePage />
      </Suspense>
    </FreshPage>
  );
}
