import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";

import { MyTasksRouteView } from "./my-tasks-route-view";

export const metadata: Metadata = { title: "Minhas tarefas" };

export default function MyTasksRoute() {
  return (
    <FreshPage>
      <MyTasksRouteView />
    </FreshPage>
  );
}
