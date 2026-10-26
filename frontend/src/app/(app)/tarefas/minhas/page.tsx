import type { Metadata } from "next";

import { MyTasksPage } from "@/features/tasks/components/my-tasks-page";

export const metadata: Metadata = { title: "Minhas tarefas" };

export default function MyTasksRoute() {
  return <MyTasksPage />;
}
