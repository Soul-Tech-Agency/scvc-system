import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { CHECKING_TEXT, UNKNOWN_TEXT } from "@/features/procurement/components/task-purchase-notice";
import { cameras } from "@/features/procurement/test/factories";
import { aSummary, aTask } from "@/features/tasks/test/factories";
import { errorJson, pageMeta, serveAreas, serveMe, serveMemberNames, serveSectors, wire } from "@/features/tasks/test/helpers";
import { renderPage, serveTask, serveTaskObservations } from "@/features/tasks/test/render-page";
import { seriousAxeViolations } from "@/test/axe";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { TaskRouteView } from "./[id]/task-route-view";
import { MyTasksRouteView } from "./minhas/my-tasks-route-view";
import { TasksRouteView } from "./tasks-route-view";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OPEN_TEXT = "O pedido de compra 020/2026 continua aberto em Compras.";
const task = aTask({ id: "task-1", number: 12, title: "Cotação das câmeras", status: "in_progress", caller_is_responsible: true });
const notMine = { ...task, caller_is_responsible: false };

type Answer = () => Response | Promise<Response>;
type Row = { status: string };
const page = (rows: unknown[]) => HttpResponse.json({ data: rows, meta: { page: 1, per_page: 100, total: rows.length } });
const withOpen: Answer = () => page([{ ...cameras(), quotes: undefined, quotes_count: null }, { ...cameras({ id: "r2", number: "019/2026", status: "bought" }), quotes_count: 3 }]);
const failing: Answer = () => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });

function serve(answer: Answer, shown = task) {
  const asked: string[] = [];
  serveTask(shown);
  serveTaskObservations([]);
  server.use(
    http.get("/tasks", ({ request, response }) =>
      response(200).json(wire({ data: [shown], meta: pageMeta(new URL(request.url).searchParams, 1) })),
    ),
    http.get("/tasks/mine", ({ request, response }) =>
      response(200).json(wire({ data: [shown], meta: pageMeta(new URL(request.url).searchParams, 1) })),
    ),
    http.get("/tasks/summary", ({ response }) => response(200).json(wire({ data: aSummary() }))),
    mswHttp.get(`${API_URL}/purchase-requests`, async ({ request }) => {
      const search = new URL(request.url).searchParams;
      asked.push(search.toString());
      const answered = await answer();
      if (!answered.ok) return answered;
      const { data } = (await answered.json()) as { data: Row[] };
      return page(data.filter((row) => search.get("status")?.split(",").includes(row.status)));
    }),
  );
  return asked;
}

async function fromList(name: "Concluir" | "Cancelar tarefa" = "Concluir") {
  await userEvent.click((await screen.findAllByRole("button", { name: /^Ações da tarefa/ }))[0]);
  await userEvent.click(await screen.findByRole("menuitem", { name }));
  return within(await screen.findByRole("dialog"));
}

async function fromMine() {
  await userEvent.click(await screen.findByRole("button", { name: /^Concluir a tarefa nº 12/ }));
  return within(await screen.findByRole("dialog"));
}

async function fromTask() {
  await userEvent.click((await screen.findAllByRole("button", { name: "Concluir" }))[0]);
  return within(await screen.findByRole("dialog"));
}

const PLACES: [string, ReactElement, () => ReturnType<typeof fromTask>][] = [
  ["the list", <TasksRouteView key="list" />, () => fromList()],
  ["Minhas tarefas", <MyTasksRouteView key="mine" />, fromMine],
  ["the task", <TaskRouteView key="task" id="task-1" />, fromTask],
];

describe("ending a task with purchases (AC-13)", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveAreas([]);
    serveSectors([]);
    serveMemberNames();
  });

  it.each(PLACES)("names the open request, from %s", async (_name, ui, conclude) => {
    const asked = serve(withOpen);
    renderPage(ui, restrictedTo("task:read", "task:update", "purchase_request:read"));
    const dialog = await conclude();
    expect(await dialog.findByText(OPEN_TEXT)).toBeInTheDocument();
    expect(dialog.queryByText(/019\/2026/)).not.toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Concluir tarefa" })).toBeEnabled();
    expect(asked).toContain(new URLSearchParams({ task_id: "task-1", per_page: "100", status: "waiting,quoting,awaiting_approval,approved,rejected" }).toString());
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it.each(PLACES)("says it can't know when the read fails, and tries again, from %s", async (_name, ui, conclude) => {
    let answer = failing;
    serve(() => answer());
    renderPage(ui, restrictedTo("task:read", "task:update", "purchase_request:read"));
    const dialog = await conclude();
    expect(await dialog.findByText(UNKNOWN_TEXT)).toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Concluir tarefa" })).toBeEnabled();
    answer = withOpen;
    await userEvent.click(dialog.getByRole("button", { name: "Tentar de novo" }));
    expect(await dialog.findByText(OPEN_TEXT)).toBeInTheDocument();
  });

  it.each(PLACES.filter(([name]) => name !== "Minhas tarefas"))(
    "shows and asks nothing to who can't read the requests, from %s",
    async (_name, ui, conclude) => {
      const asked = serve(withOpen, notMine);
      renderPage(ui, restrictedTo("task:read", "task:update"));
      const dialog = await conclude();
      expect(dialog.getByRole("button", { name: "Concluir tarefa" })).toBeEnabled();
      expect(dialog.queryByText(UNKNOWN_TEXT)).not.toBeInTheDocument();
      expect(dialog.queryByText(CHECKING_TEXT)).not.toBeInTheDocument();
      expect(dialog.queryByText(OPEN_TEXT)).not.toBeInTheDocument();
      expect(asked).toEqual([]);
    },
  );

  it("says it is still checking, then names the request, when canceling", async () => {
    let answerNow: (response: Response) => void = () => undefined;
    serve(() => new Promise<Response>((resolve) => (answerNow = resolve)));
    renderPage(<TasksRouteView />, restrictedTo("task:read", "task:update", "purchase_request:read"));
    const dialog = await fromList("Cancelar tarefa");
    expect(await dialog.findByText(CHECKING_TEXT)).toBeInTheDocument();
    await vi.waitFor(() => {
      answerNow(withOpen() as Response);
      expect(dialog.queryByText(CHECKING_TEXT)).not.toBeInTheDocument();
    });
    expect(await dialog.findByText(OPEN_TEXT)).toBeInTheDocument();
  });

  it("warns of nothing when every request is closed", async () => {
    serve(() => page([{ ...cameras({ status: "canceled" }), quotes_count: 3 }]));
    renderPage(<MyTasksRouteView />, restrictedTo());
    const dialog = await fromMine();
    await vi.waitFor(() => expect(dialog.queryByText(CHECKING_TEXT)).not.toBeInTheDocument());
    expect(dialog.queryByRole("status")).not.toBeInTheDocument();
  });
});
