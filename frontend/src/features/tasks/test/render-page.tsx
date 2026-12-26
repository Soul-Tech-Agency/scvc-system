import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import type { Task } from "../api/tasks";
import { anEntry } from "./factories";
import { wire } from "./helpers";

export function renderPage(ui: ReactElement, membership?: ActiveCompany["membership"]) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory>{ui}</NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

export function serveTask(task: Task | (() => Task)) {
  server.use(
    http.get("/tasks/{id}/timeline", ({ response }) => response(200).json(wire({ data: [anEntry()], next_cursor: null }))),
    http.get("/tasks/{id}/files", ({ response }) => response(200).json({ data: [] })),
    http.get("/tasks/{id}/steps", ({ response }) => response(200).json({ data: [] })),
    http.get("/tasks/{id}", ({ params, response }) =>
      params.id === "people" ? (undefined as never) : response(200).json(wire({ data: typeof task === "function" ? task() : task })),
    ),
  );
}
