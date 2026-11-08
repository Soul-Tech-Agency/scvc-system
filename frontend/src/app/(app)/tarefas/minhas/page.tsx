import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { MyTasksPage } from "@/features/tasks/components/my-tasks-page";

export const metadata: Metadata = { title: "Minhas tarefas" };

export default function MyTasksRoute() {
  return (
    <FreshPage>
      <MyTasksPage />
    </FreshPage>
  );
}
