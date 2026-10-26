import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { pageMeta } from "./helpers";

type TaskData = components["schemas"]["TaskData"];
type ObservationData = components["schemas"]["ObservationData"];

export function renderPage(ui: ReactElement, membership?: ActiveCompany["membership"]) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory>{ui}</NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

export function serveTask(task: TaskData | (() => TaskData)) {
  server.use(
    http.get("/tasks/{id}", ({ response }) => response(200).json({ data: typeof task === "function" ? task() : task })),
  );
}

export function serveTaskObservations(rows: ObservationData[], total?: number) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/observations", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      queries.push(query);
      return response(200).json({ data: rows, meta: pageMeta(query, total ?? rows.length) });
    }),
  );
  return queries;
}
